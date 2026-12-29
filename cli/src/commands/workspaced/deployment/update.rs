use std::{
	collections::BTreeMap,
	fmt::{self, Display, Formatter},
	path::PathBuf,
};

use inquire::{Confirm, CustomType, CustomUserError, Select, Text, validator::Validation};
use models::{
	api::workspace::{deployment::*, runner::*},
	utils::constants::CONTAINER_REGISTRY_URL,
};

use super::{
	check_volume_path,
	create::{Probe, ProbeArgs, ProbeInputs},
	edit_variables,
	read_config_mount,
	read_env_file,
	resolve_env_secret,
};
use crate::{prelude::*, tui::Input};

/// Change a deployment
///
/// Only what is given changes, and the rest of the deployment stays as it
/// is. Its registry and its image can't change. On a terminal, a deployment
/// that is given with nothing to change is asked what to change.
#[derive(Command)]
#[command(validate = check, form = false)]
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

/// Confirms moving a deployment that has volumes to another runner, which
/// deletes them on the runner it leaves
fn confirm_move(ctx: &WorkspaceContext, name: &str, yes: &Confirmation) -> Result<(), AppError> {
	ctx.confirm(
		&format!(
			"Move deployment `{name}` in the workspace `{}` to another runner? Its volumes on the \
			 runner it leaves will be deleted",
			ctx.workspace_name
		),
		yes,
	)
}

/// Sends a deployment as it is to be from now on, and says that it was
/// updated
async fn send_update(
	ctx: &WorkspaceContext,
	deployment_id: Uuid,
	request: UpdateDeploymentRequest,
) -> Result<Output<ApiSuccessResponseBody<()>>, AppError> {
	let name = request.name.clone();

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
			.body(request)
			.build(),
	)
	.await?;

	Ok(Output {
		text: format!("Updated deployment `{name}`"),
		json: ApiSuccessResponseBody::empty(),
	})
}

/// What `deployment update` lists when it asks what to change: the parts of
/// a deployment that can be changed there, and the two rows that end the
/// question
#[derive(Clone, Copy, PartialEq)]
enum Section {
	/// The name of the deployment
	Name,
	/// The tag of its image
	Tag,
	/// The runner it runs on
	Runner,
	/// The fewest and the most instances it runs
	Instances,
	/// The ports it exposes
	Ports,
	/// Its environment variables
	Variables,
	/// Sends the changes
	Save,
	/// Leaves without changing anything
	Cancel,
}

/// A row of the list that `deployment update` asks what to change on
struct SectionChoice {
	/// What the row is of
	section: Section,
	/// What it is listed as: the part with what it holds
	shown: String,
}

impl Display for SectionChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.shown)
	}
}

/// A row of the list that the ports of a deployment are changed on: the ones
/// it exposes, and below them what can be done
#[derive(Clone, Copy, PartialEq)]
enum PortChoice {
	/// A port it exposes, which picking asks whether to stop exposing
	Port(u16),
	/// Exposes another
	Add,
	/// Leaves the list
	Done,
}

impl Display for PortChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Port(port) => write!(f, "{port}"),
			Self::Add => f.write_str("+ Add one"),
			Self::Done => f.write_str("Done"),
		}
	}
}

/// Refuses an empty answer to a question that needs one
fn required(given: &str) -> Result<Validation, CustomUserError> {
	Ok(if given.is_empty() {
		Validation::Invalid("It can't be empty".into())
	} else {
		Validation::Valid
	})
}

/// Asks for changes to the ports a deployment exposes, on a list of them: to
/// stop exposing one, or to expose another. One that is in `probed`, which a
/// probe checks, can't be taken away.
fn edit_ports(
	ports: &mut BTreeMap<StringifiedU16, ExposedPortType>,
	probed: &[u16],
) -> Result<(), AppError> {
	let mut help = None::<String>;

	loop {
		let mut options = ports
			.keys()
			.map(|port| PortChoice::Port(port.value()))
			.collect::<Vec<_>>();
		options.extend([PortChoice::Add, PortChoice::Done]);
		let cursor = options
			.iter()
			.position(|option| *option == PortChoice::Add)
			.unwrap_or_default();

		let mut select = Select::new("Ports", options)
			.without_filtering()
			.with_starting_cursor(cursor);
		if let Some(help) = &help {
			select = select.with_help_message(help);
		}

		let picked = select.prompt_skippable()?;
		help = None;

		match picked {
			Some(PortChoice::Port(port)) if probed.contains(&port) => {
				help = Some(format!(
					"A probe checks {port}. Change the probe first, with its flags"
				));
			}
			Some(PortChoice::Port(port)) => {
				if Confirm::new(&format!("Stop exposing {port}?"))
					.with_default(false)
					.prompt_skippable()? ==
					Some(true)
				{
					ports.remove(&StringifiedU16::new(port));
				}
			}
			Some(PortChoice::Add) => {
				let exposed = ports.keys().map(StringifiedU16::value).collect::<Vec<_>>();

				let Some(port) = Text::new("HTTP port to expose")
					.with_validator(move |given: &str| {
						Ok(match given.parse::<u16>() {
							Ok(port) if exposed.contains(&port) => {
								Validation::Invalid("It is exposed already".into())
							}
							Ok(_) => Validation::Valid,
							Err(_) => Validation::Invalid("Enter a port, from 0 to 65535".into()),
						})
					})
					.prompt_skippable()?
				else {
					continue;
				};

				if let Ok(port) = port.parse::<u16>() {
					ports.insert(StringifiedU16::new(port), ExposedPortType::Http);
				}
			}
			Some(PortChoice::Done) | None => return Ok(()),
		}
	}
}

/// Asks what to change in a deployment, on a list of the parts that can be
/// changed there with what each holds, until the changes are saved: the
/// deployment is then sent as it is to be, with everything else as
/// `deployment` and `current` have it, after the confirmation of a move to
/// another runner. A save that is refused, by the API or at that
/// confirmation, goes back to the list and says why. Leaving the list
/// changes nothing.
async fn ask_changes(
	ctx: &WorkspaceContext,
	deployment_id: Uuid,
	deployment: &Deployment,
	current: &DeploymentRunningDetails,
	yes: &Confirmation,
) -> Result<Output<ApiSuccessResponseBody<()>>, AppError> {
	let names = resources_info(
		ctx,
		current
			.environment_variables
			.values()
			.filter_map(EnvironmentVariableValue::secret_id)
			.chain([deployment.runner]),
	)
	.await?;
	let mut secrets = current
		.environment_variables
		.values()
		.filter_map(EnvironmentVariableValue::secret_id)
		.filter_map(|secret_id| Some((secret_id, names.get(&secret_id)?.name.clone())))
		.collect::<BTreeMap<_, _>>();

	let mut name = deployment.name.clone();
	let mut tag = deployment.image_tag.clone();
	let mut runner = (
		deployment.runner,
		names
			.get(&deployment.runner)
			.map(|runner| runner.name.clone())
			.unwrap_or_else(|| deployment.runner.to_string()),
	);
	let mut edited = current.clone();

	let probed = [&current.startup_probe, &current.liveness_probe]
		.into_iter()
		.flatten()
		.map(|probe| probe.port)
		.collect::<Vec<_>>();
	let mut last = Section::Name;
	let mut help = None::<String>;

	loop {
		let row = |section: Section, holds: String, changed: bool| SectionChoice {
			section,
			shown: match changed {
				true => format!("{holds} (changed)"),
				false => holds,
			},
		};

		let mut rows = vec![
			row(
				Section::Name,
				format!("Name: {name}"),
				name != deployment.name,
			),
			row(
				Section::Tag,
				format!("Tag: {tag}"),
				tag != deployment.image_tag,
			),
			row(
				Section::Runner,
				format!("Runner: {}", runner.1),
				runner.0 != deployment.runner,
			),
			row(
				Section::Instances,
				match edited.min_horizontal_scale == edited.max_horizontal_scale {
					true => format!("Instances: {}", edited.min_horizontal_scale),
					false => format!(
						"Instances: {} to {}",
						edited.min_horizontal_scale, edited.max_horizontal_scale
					),
				},
				edited.min_horizontal_scale != current.min_horizontal_scale ||
					edited.max_horizontal_scale != current.max_horizontal_scale,
			),
			row(
				Section::Ports,
				match edited.ports.is_empty() {
					true => "Ports: none".to_string(),
					false => format!(
						"Ports: {}",
						edited
							.ports
							.keys()
							.map(ToString::to_string)
							.collect::<Vec<_>>()
							.join(", ")
					),
				},
				edited.ports != current.ports,
			),
			row(
				Section::Variables,
				match edited.environment_variables.len() {
					0 => "Environment variables: none".to_string(),
					count => format!("Environment variables: {count}"),
				},
				edited.environment_variables != current.environment_variables,
			),
		];

		let changed = rows.iter().any(|row| row.shown.ends_with(" (changed)"));

		rows.extend([
			SectionChoice {
				section: Section::Save,
				shown: "Save".to_string(),
			},
			SectionChoice {
				section: Section::Cancel,
				shown: "Cancel".to_string(),
			},
		]);
		let cursor = rows
			.iter()
			.position(|row| row.section == last)
			.unwrap_or_default();
		let page_size = rows.len();

		let mut select = Select::new("What do you want to change?", rows)
			.without_filtering()
			.with_starting_cursor(cursor)
			.with_page_size(page_size);
		if let Some(help) = &help {
			select = select.with_help_message(help);
		}

		last = select.prompt()?.section;
		help = None;

		match last {
			Section::Name => {
				if let Some(given) = Text::new("Name")
					.with_initial_value(&name)
					.with_validator(required)
					.prompt_skippable()?
				{
					name = given;
				}
			}
			Section::Tag => {
				if let Some(given) = Text::new("Tag")
					.with_initial_value(&tag)
					.with_validator(required)
					.prompt_skippable()?
				{
					tag = given;
				}
			}
			Section::Runner => {
				let mut picked = Input::new(None);

				match crate::tui::search::<Runner>(ctx, &(), "Runner", &mut picked, true).await {
					Ok(_) => {}
					Err(AppError::InvalidInput(message)) => help = Some(message),
					Err(error) => return Err(error),
				}

				if let Some(picked) = picked.shown().zip(picked.into_value()) {
					runner = (picked.1, picked.0);
				}
			}
			Section::Instances => {
				let Some(min) = CustomType::<u16>::new("Fewest instances")
					.with_default(edited.min_horizontal_scale)
					.with_error_message("Enter a whole number")
					.with_validator(|scale: &u16| {
						Ok(match super::at_least_one(scale) {
							Ok(()) => Validation::Valid,
							Err(error) => Validation::Invalid(error.into()),
						})
					})
					.prompt_skippable()?
				else {
					continue;
				};
				let Some(max) = CustomType::<u16>::new("Most instances")
					.with_default(edited.max_horizontal_scale.max(min))
					.with_error_message("Enter a whole number")
					.with_validator(move |scale: &u16| {
						Ok(if *scale < min {
							Validation::Invalid("It can't be less than the fewest".into())
						} else {
							Validation::Valid
						})
					})
					.prompt_skippable()?
				else {
					continue;
				};

				edited.min_horizontal_scale = min;
				edited.max_horizontal_scale = max;
			}
			Section::Ports => edit_ports(&mut edited.ports, &probed)?,
			Section::Variables => {
				edit_variables(ctx, &mut edited.environment_variables, &mut secrets).await?;
			}
			Section::Save if changed => {
				let saved = async {
					if runner.0 != deployment.runner && !current.volumes.is_empty() {
						confirm_move(ctx, &deployment.name, yes)?;
					}

					send_update(
						ctx,
						deployment_id,
						UpdateDeploymentRequest {
							name: name.clone(),
							image_tag: tag.clone(),
							runner: runner.0,
							machine_type: deployment.machine_type,
							running_details: edited.clone(),
						},
					)
					.await
				}
				.await;

				match saved {
					Err(AppError::Aborted) => help = Some("It wasn't saved".to_string()),
					Err(AppError::ApiError { message, .. }) => help = Some(message),
					saved => return saved,
				}
			}
			Section::Save => help = Some("Nothing is changed yet".to_string()),
			Section::Cancel => return Err(AppError::Aborted),
		}
	}
}

impl Command for UpdateDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if ctx.interactable() && inputs.deployment.get().is_none() {
			crate::tui::search::<Deployment>(
				ctx,
				&(),
				"The deployment to update",
				&mut inputs.deployment,
				false,
			)
			.await?;
		}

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

		if name.is_none() &&
			tag.is_none() &&
			runner.is_none() &&
			min_horizontal_scale.is_none() &&
			max_horizontal_scale.is_none() &&
			deploy_on_push.is_none() &&
			port.is_empty() &&
			env.is_empty() &&
			env_secret.is_empty() &&
			env_file.is_none() &&
			startup_probe.is_keep() &&
			liveness_probe.is_keep() &&
			config_mount.is_empty() &&
			volume.is_empty()
		{
			if !ctx.interactable() {
				return Err(AppError::InvalidInput(
					"nothing to update: pass at least one flag".to_string(),
				));
			}

			let GetDeploymentInfoResponse {
				deployment,
				running_details,
			} = get_deployment(ctx, deployment_id).await?;

			return ask_changes(ctx, deployment_id, &deployment.data, &running_details, &yes).await;
		}

		let GetDeploymentInfoResponse {
			mut deployment,
			running_details: mut current,
		} = get_deployment(ctx, deployment_id).await?;

		if runner.is_some_and(|runner| runner != deployment.data.runner) &&
			!current.volumes.is_empty()
		{
			confirm_move(ctx, &deployment.data.name, &yes)?;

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
				DeploymentRegistry::External { .. }
			) {
			return Err(AppError::InvalidInput(format!(
				"Only Patr's in-build registry ({CONTAINER_REGISTRY_URL}) supports --deploy-on-push"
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
			for (key, value) in
				read_env_file(&path).map_err(|error| error.for_flag("--env-file"))?
			{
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

		send_update(
			ctx,
			deployment_id,
			UpdateDeploymentRequest {
				name,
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
			},
		)
		.await
	}
}
