use std::{collections::BTreeMap, path::PathBuf};

use models::api::workspace::{deployment::*, runner::*};

use super::{
	check_volume_path,
	create::{Probe, ProbeArgs, ProbeInputs},
	parse_env_file,
	read_config_mount,
	resolve_env_secret,
};
use crate::prelude::*;

/// Change a deployment
///
/// Only what is given changes, and the rest of the deployment stays as it
/// is. Its registry and its image can't change.
#[derive(Command)]
#[command(submit = "Update deployment", validate = check)]
pub struct UpdateDeployment {
	/// The deployment to update
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// The new name of the deployment
	#[tui(text, short = 'n')]
	pub name: Option<String>,
	/// The tag of the image
	#[tui(text, short = 't')]
	pub tag: Option<String>,
	/// The runner to run the deployment on
	///
	/// Moving a deployment to another runner deletes its volumes on the one
	/// it leaves.
	#[tui(search = Runner)]
	pub runner: Option<Uuid>,
	/// The fewest instances to run
	#[tui(
		number,
		alias = "min",
		alias = "min-scale",
		validate = super::at_least_one
	)]
	pub min_horizontal_scale: Option<u16>,
	/// The most instances to run
	#[tui(number, alias = "max", alias = "max-scale")]
	pub max_horizontal_scale: Option<u16>,
	/// Deploy again when a new image is pushed to the Patr registry
	#[tui(flag)]
	pub deploy_on_push: Option<bool>,
	/// The ports to expose
	///
	/// Given once per port as `PORT:TYPE`, where `TYPE` is `http`.
	#[tui(map, short = 'p', alias = "ports", separator = ':')]
	pub port: MapPatch<StringifiedU16, ExposedPortType>,
	/// The environment variables to set
	///
	/// Given once per variable as `KEY=VALUE`. One that comes from a secret
	/// is set to the value instead. `--remove-env` removes a variable whether
	/// it holds a value or comes from a secret.
	#[tui(map, short = 'e', alias = "environment")]
	pub env: MapPatch<String, String>,
	/// The environment variables to set from secrets
	///
	/// Given once per variable as `KEY=SECRET`, where `SECRET` is the name or
	/// the ID of a secret. One that holds a value comes from the secret
	/// instead. `--remove-env` removes one.
	#[tui(map)]
	pub env_secret: BTreeMap<String, String>,
	/// A dotenv file of environment variables to set
	///
	/// A variable that `--env` or `--env-secret` also sets is left as they set
	/// it, and one that `--remove-env` removes is left out.
	#[tui(file)]
	pub env_file: Option<PathBuf>,
	/// The startup probe, which is checked to tell when the deployment is up
	#[tui(struct)]
	pub startup_probe: Patch<Probe>,
	/// The liveness probe, which is checked to tell whether the deployment is
	/// still up
	#[tui(struct)]
	pub liveness_probe: Patch<Probe>,
	/// The files to mount in the container
	///
	/// Given once per file as `PATH=FILE`, where `PATH` is where the container
	/// sees the file and `FILE` is the file to read it from.
	#[tui(map(file), alias = "mount")]
	pub config_mount: MapPatch<String, PathBuf>,
	/// The paths in the container to keep on a volume
	///
	/// What is written under them survives restarts and new images. A
	/// deployment with any runs a single instance. Removing one leaves what is
	/// on it on the runner, where adding the path again finds it, until the
	/// deployment is deleted or moved to another runner.
	#[tui(list(text), alias = "volumes")]
	pub volume: ListPatch<String>,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

/// Refuses a maximum scale that is below the minimum, a variable that is set
/// by both `--env` and `--env-secret`, and a volume at a path that can't hold
/// one
fn check(command: &UpdateDeployment) -> Result<(), AppError> {
	if let (Some(min), Some(max)) = (command.min_horizontal_scale, command.max_horizontal_scale) &&
		max < min
	{
		return Err(AppError::InvalidInput(
			"--max-horizontal-scale can't be less than --min-horizontal-scale".to_string(),
		));
	}

	if let Some(key) = command
		.env
		.set
		.keys()
		.find(|key| command.env_secret.contains_key(*key))
	{
		return Err(AppError::InvalidInput(format!(
			"`{key}` is set by both --env and --env-secret"
		)));
	}

	for path in &command.volume.add {
		check_volume_path(path)?;
	}

	Ok(())
}

/// Gets a deployment as it is now
async fn get_deployment(
	ctx: &WorkspaceContext,
	deployment_id: Uuid,
) -> Result<GetDeploymentInfoResponse, AppError> {
	Ok(make_request(
		ApiRequest::<GetDeploymentInfoRequest>::builder()
			.path(GetDeploymentInfoPath {
				workspace_id: ctx.workspace_id,
				deployment_id,
			})
			.headers(GetDeploymentInfoRequestHeaders {
				authorization: ctx.actor.token().clone(),
				user_agent: constants::USER_AGENT,
			})
			.build(),
	)
	.await?
	.body)
}

impl Command for UpdateDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactive &&
			![
				inputs.name.is_given(),
				inputs.tag.is_given(),
				inputs.runner.is_given(),
				inputs.min_horizontal_scale.is_given(),
				inputs.max_horizontal_scale.is_given(),
				inputs.deploy_on_push.is_given(),
				inputs.port.is_given(),
				inputs.env.is_given(),
				inputs.env_secret.is_given(),
				inputs.env_file.is_given(),
				inputs.startup_probe.is_given(),
				inputs.liveness_probe.is_given(),
				inputs.config_mount.is_given(),
				inputs.volume.is_given(),
			]
			.contains(&true)
		{
			return Err(AppError::InvalidInput(
				"nothing to update: pass at least one flag, or --interactive to edit it on a form"
					.to_string(),
			));
		}

		if !ctx.interactable() {
			return Ok(());
		}

		if inputs.deployment.get().is_none() {
			crate::tui::search::<Deployment>(
				ctx,
				&(),
				"The deployment to update",
				&mut inputs.deployment,
				false,
			)
			.await?;
		}

		let Some(deployment_id) = inputs.deployment.get().copied() else {
			return Ok(());
		};

		let GetDeploymentInfoResponse {
			deployment,
			running_details,
		} = get_deployment(ctx, deployment_id).await?;

		let names = resources_info(
			ctx,
			running_details
				.environment_variables
				.values()
				.filter_map(EnvironmentVariableValue::secret_id)
				.chain([deployment.runner]),
		)
		.await?;

		if !inputs.runner.is_given() {
			match names.get(&deployment.runner) {
				Some(runner) => inputs
					.runner
					.set_labelled(deployment.runner, runner.name.clone()),
				None => inputs.runner.set(deployment.runner),
			}
		}

		inputs.name.fill(deployment.data.name);
		inputs.tag.fill(deployment.data.image_tag);
		inputs
			.min_horizontal_scale
			.fill(running_details.min_horizontal_scale);
		inputs
			.max_horizontal_scale
			.fill(running_details.max_horizontal_scale);
		inputs.deploy_on_push.fill(running_details.deploy_on_push);
		inputs.port.fill(running_details.ports);

		let mut env = BTreeMap::new();
		let mut env_secret = Vec::new();

		for (key, value) in running_details.environment_variables {
			if inputs
				.env_secret
				.get()
				.is_some_and(|set| set.contains_key(&key))
			{
				continue;
			}

			match value {
				EnvironmentVariableValue::String(value) => {
					env.insert(key, value);
				}
				EnvironmentVariableValue::Secret { from_secret } => env_secret.push((
					key,
					match names.get(&from_secret) {
						Some(secret) => format!("from secret `{}`", secret.name),
						None => format!("from secret ID `{from_secret}`"),
					},
				)),
			}
		}

		inputs.env.fill(env);
		inputs.env.fill_current(env_secret);

		if let Some(DeploymentProbe { port, path }) = running_details.startup_probe {
			inputs.startup_probe.fill(|probe| {
				probe.port.fill(port);
				probe.path.fill(path);
			});
		}
		if let Some(DeploymentProbe { port, path }) = running_details.liveness_probe {
			inputs.liveness_probe.fill(|probe| {
				probe.port.fill(port);
				probe.path.fill(path);
			});
		}

		inputs.config_mount.fill_current(
			running_details
				.config_mounts
				.into_keys()
				.map(|path| (path, "current file".to_string())),
		);
		inputs
			.volume
			.fill(running_details.volumes.into_keys().collect());

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			name,
			tag,
			runner,
			min_horizontal_scale,
			max_horizontal_scale,
			deploy_on_push,
			port,
			env,
			env_secret,
			env_file,
			startup_probe,
			liveness_probe,
			config_mount,
			volume,
			yes,
		} = self;

		let GetDeploymentInfoResponse {
			mut deployment,
			running_details: mut current,
		} = get_deployment(ctx, deployment_id).await?;

		if runner.is_some_and(|runner| runner != deployment.data.runner) &&
			!current.volumes.is_empty()
		{
			ctx.confirm(
				&format!(
					"Move deployment `{}` in the workspace `{}` to another runner? Its volumes \
					 on the runner it leaves will be deleted",
					deployment.data.name, ctx.workspace_name
				),
				&yes,
			)?;

			// The question can sit unanswered for a while, so the deployment is
			// read again, and what is sent back is merged into what is there now.
			GetDeploymentInfoResponse {
				deployment,
				running_details: current,
			} = get_deployment(ctx, deployment_id).await?;
		}

		let name = name.unwrap_or(deployment.data.name);
		let runner = runner.unwrap_or(deployment.data.runner);

		if deploy_on_push == Some(true) &&
			matches!(
				deployment.data.registry,
				DeploymentRegistry::ExternalRegistry { .. }
			) {
			return Err(AppError::InvalidInput(format!(
				"Only Patr's in-build registry ({PatrRegistry}) supports --deploy-on-push"
			)));
		}

		let min_horizontal_scale = min_horizontal_scale.unwrap_or(current.min_horizontal_scale);
		let max_horizontal_scale = max_horizontal_scale.unwrap_or(current.max_horizontal_scale);

		if max_horizontal_scale < min_horizontal_scale {
			return Err(AppError::InvalidInput(format!(
				"the deployment would run {min_horizontal_scale} to {max_horizontal_scale} \
				 instances: --max-horizontal-scale can't be less than --min-horizontal-scale"
			)));
		}

		let ports = port.merge(current.ports);

		let startup_probe = startup_probe
			.map(|Probe { port, path }| DeploymentProbe { port, path })
			.merge(current.startup_probe);
		let liveness_probe = liveness_probe
			.map(|Probe { port, path }| DeploymentProbe { port, path })
			.merge(current.liveness_probe);

		for (name, probe) in [("startup", &startup_probe), ("liveness", &liveness_probe)] {
			if let Some(probe) = probe &&
				!ports.contains_key(&StringifiedU16::new(probe.port))
			{
				return Err(AppError::InvalidInput(format!(
					"the {name} probe checks port {}, which isn't exposed: expose it with \
					 --port, or change the probe with --{name}-probe-port or \
					 --clear-{name}-probe",
					probe.port
				)));
			}
		}

		let remove = env.remove;
		let mut set = BTreeMap::new();

		if let Some(path) = env_file {
			let contents = std::fs::read_to_string(&path).map_err(|error| {
				AppError::InvalidInput(format!("`{}` can't be read: {error}", path.display()))
					.for_flag("--env-file")
			})?;

			for (key, value) in parse_env_file(&contents, &path)? {
				if !remove.contains(&key) {
					set.insert(key, EnvironmentVariableValue::String(value));
				}
			}
		}

		set.extend(
			env.set
				.into_iter()
				.map(|(key, value)| (key, EnvironmentVariableValue::String(value))),
		);

		for (key, secret) in env_secret {
			let from_secret = resolve_env_secret(ctx, &key, &secret).await?;

			set.insert(key, EnvironmentVariableValue::Secret { from_secret });
		}

		let environment_variables = MapPatch { set, remove }.merge(current.environment_variables);

		let config_mounts = MapPatch {
			set: config_mount
				.set
				.into_iter()
				.map(|(path, file)| Ok((path, read_config_mount(&file)?)))
				.collect::<Result<BTreeMap<_, _>, AppError>>()?,
			remove: config_mount.remove,
		}
		.merge(current.config_mounts);

		let mut current_volumes = current.volumes;

		let volumes = volume
			.merge(current_volumes.keys().cloned().collect())
			.into_iter()
			.map(|path| {
				let config = current_volumes.remove(&path).unwrap_or(VolumeConfig {});

				(path, config)
			})
			.collect();

		make_request(
			ApiRequest::<UpdateDeploymentRequest>::builder()
				.path(UpdateDeploymentPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.headers(UpdateDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateDeploymentRequest {
					name: name.clone(),
					image_tag: tag.unwrap_or(deployment.data.image_tag),
					runner,
					machine_type: deployment.data.machine_type,
					running_details: DeploymentRunningDetails {
						deploy_on_push: deploy_on_push.unwrap_or(current.deploy_on_push),
						min_horizontal_scale,
						max_horizontal_scale,
						ports,
						environment_variables,
						startup_probe,
						liveness_probe,
						config_mounts,
						volumes,
					},
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Updated deployment `{name}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
