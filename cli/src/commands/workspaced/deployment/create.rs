use std::{
	collections::BTreeMap,
	path::{Path, PathBuf},
};

use models::api::workspace::{container_registry::*, deployment::*, runner::*, secret::*};

use crate::prelude::*;

/// The machine type every deployment is created with, which is the one the
/// dashboard creates them with
const MACHINE_TYPE: &str = "b3cf3771fa394281bfdfeb2e65a061b6";

/// The largest file a config mount can hold, which is the largest the
/// dashboard takes
const MAX_CONFIG_MOUNT_SIZE: usize = 1024 * 1024;

/// The longest path a volume can be mounted at
const MAX_VOLUME_PATH_LENGTH: usize = 4096;

/// How to check on a deployment
#[derive(TuiStruct)]
pub struct Probe {
	/// The port to check, which has to be one of the ports that are exposed
	#[tui(number)]
	pub port: u16,
	/// The path to request
	#[tui(text)]
	pub path: String,
}

/// Create a new deployment
#[derive(Command)]
#[command(submit = "Create deployment", validate = check)]
pub struct CreateDeployment {
	/// The name of the deployment
	#[tui(text, positional)]
	pub name: String,
	/// The registry the image is in
	///
	/// `registry.patr.cloud` is the Patr registry.
	#[tui(text, short = 'r', env = "PATR_DEPLOYMENT_REGISTRY")]
	pub registry: String,
	/// The repository the image is in, when the registry is the Patr registry
	#[tui(search = ContainerRepository)]
	pub repository: Option<Uuid>,
	/// The image to run, when the registry isn't the Patr registry
	///
	/// It can also hold the registry and the tag, as in `ghcr.io/org/app:v2`,
	/// in place of `--registry` and `--tag`.
	#[tui(text, short = 'i', env = "PATR_DEPLOYMENT_IMAGE")]
	pub image: Option<String>,
	/// The tag of the image
	#[tui(
		text,
		short = 't',
		default = "latest".to_string(),
		env = "PATR_DEPLOYMENT_TAG"
	)]
	pub tag: String,
	/// Deploy again when a new image is pushed to the Patr registry
	#[tui(flag, env = "PATR_DEPLOYMENT_DEPLOY_ON_PUSH")]
	pub deploy_on_push: bool,
	/// The runner to run the deployment on
	#[tui(search = Runner, env = "PATR_DEPLOYMENT_RUNNER")]
	pub runner: Uuid,
	/// The fewest instances to run
	#[tui(
		number,
		alias = "min",
		alias = "min-scale",
		default = 1,
		validate = at_least_one,
		env = "PATR_DEPLOYMENT_MIN_HORIZONTAL_SCALE"
	)]
	pub min_horizontal_scale: u16,
	/// The most instances to run
	#[tui(
		number,
		alias = "max",
		alias = "max-scale",
		default = 1,
		env = "PATR_DEPLOYMENT_MAX_HORIZONTAL_SCALE"
	)]
	pub max_horizontal_scale: u16,
	/// The ports to expose
	///
	/// Given once per port as `PORT:TYPE`, where `TYPE` is `http`.
	#[tui(
		map,
		short = 'p',
		alias = "ports",
		separator = ':',
		env = "PATR_DEPLOYMENT_PORTS"
	)]
	pub port: BTreeMap<StringifiedU16, ExposedPortType>,
	/// The environment variables to set
	///
	/// Given once per variable as `KEY=VALUE`.
	#[tui(map, short = 'e', alias = "environment")]
	pub env: BTreeMap<String, String>,
	/// The environment variables to set from secrets
	///
	/// Given once per variable as `KEY=SECRET`, where `SECRET` is the name or
	/// the ID of a secret.
	#[tui(map)]
	pub env_secret: BTreeMap<String, String>,
	/// A dotenv file of environment variables to set
	///
	/// A variable that `--env` or `--env-secret` also sets is left as they set
	/// it.
	#[tui(file)]
	pub env_file: Option<PathBuf>,
	/// The startup probe, which is checked to tell when the deployment is up
	#[tui(struct)]
	pub startup_probe: Option<Probe>,
	/// The liveness probe, which is checked to tell whether the deployment is
	/// still up
	#[tui(struct)]
	pub liveness_probe: Option<Probe>,
	/// The files to mount in the container
	///
	/// Given once per file as `PATH=FILE`, where `PATH` is where the container
	/// sees the file and `FILE` is the file to read it from.
	#[tui(map(file), alias = "mount")]
	pub config_mount: BTreeMap<String, PathBuf>,
	/// The paths in the container to keep on a volume
	///
	/// What is written under them survives restarts and new images. A
	/// deployment with any runs a single instance.
	#[tui(list(text), alias = "volumes")]
	pub volume: Option<Vec<String>>,
	/// Start the deployment once it is created
	#[tui(flag, default = true, env = "PATR_DEPLOYMENT_DEPLOY_ON_CREATE")]
	pub deploy_on_create: bool,
}

/// Reads the variables out of a dotenv file, which holds a `KEY=VALUE` on
/// each line. Blank lines and lines that start with `#` are skipped, and so
/// is an `export` before the key. A value can be in single or double quotes,
/// which are taken off it, and a `#` after the value starts a comment: after
/// the closing quote of a quoted value, or after a space in one that isn't
/// quoted. Nothing in a value is escaped or substituted.
///
/// A line that isn't one of those is refused by its number alone, since what
/// it holds may be a secret.
fn parse_env_file(contents: &str, path: &Path) -> Result<Vec<(String, String)>, AppError> {
	let mut variables = vec![];

	for (index, line) in contents.lines().enumerate() {
		let refused = || {
			AppError::InvalidInput(format!(
				"line {} of `{}` isn't a `KEY=VALUE`",
				index + 1,
				path.display()
			))
			.for_flag("--env-file")
		};

		let line = line.trim();

		if line.is_empty() || line.starts_with('#') {
			continue;
		}

		let line = line
			.strip_prefix("export ")
			.map_or(line, |variable| variable.trim_start());
		let (key, value) = line.split_once('=').ok_or_else(refused)?;
		let key = key.trim_end();
		let value = value.trim_start();

		if key.is_empty() || key.contains(char::is_whitespace) {
			return Err(refused());
		}

		let value = match value.chars().next() {
			Some(quote @ ('"' | '\'')) => {
				let (value, rest) = value[1..].split_once(quote).ok_or_else(refused)?;
				let rest = rest.trim_start();

				if !rest.is_empty() && !rest.starts_with('#') {
					return Err(refused());
				}

				value
			}
			Some('#') => "",
			_ => value
				.find(" #")
				.or_else(|| value.find("\t#"))
				.map_or(value, |comment| &value[..comment])
				.trim_end(),
		};

		variables.push((key.to_string(), value.to_string()));
	}

	Ok(variables)
}

/// Refuses a scale of no instances
fn at_least_one(scale: &u16) -> Result<(), AppError> {
	if *scale < 1 {
		return Err(AppError::InvalidInput(
			"a deployment runs at least 1 instance".to_string(),
		));
	}

	Ok(())
}

/// Refuses a maximum scale that is below the minimum, an image that doesn't
/// go with its registry, a variable that is set twice, a probe of a port that
/// isn't exposed, and a volume at a path that can't hold one
fn check(command: &CreateDeployment) -> Result<(), AppError> {
	if command.max_horizontal_scale < command.min_horizontal_scale {
		return Err(AppError::InvalidInput(
			"--max-horizontal-scale can't be less than --min-horizontal-scale".to_string(),
		));
	}

	if command.registry == PatrRegistry.to_string() {
		if command.image.is_some() {
			return Err(AppError::InvalidInput(format!(
				"--image can't be given with the registry `{PatrRegistry}`, which takes \
				 --repository"
			)));
		}
		if command.repository.is_none() {
			return Err(AppError::InvalidInput(format!(
				"--repository is needed with the registry `{PatrRegistry}`"
			)));
		}
	} else {
		if command.deploy_on_push {
			return Err(AppError::InvalidInput(format!(
				"Only Patr's in-build registry (--registry {PatrRegistry}) supports --deploy-on-push"
			)));
		}
		if command.repository.is_some() {
			return Err(AppError::InvalidInput(format!(
				"--repository need --registry to be `{PatrRegistry}`"
			)));
		}
		if command.image.is_none() {
			return Err(AppError::InvalidInput(
				"--image is needed with a registry that isn't the Patr registry".to_string(),
			));
		}
	}

	if let Some(key) = command
		.env
		.keys()
		.find(|key| command.env_secret.contains_key(*key))
	{
		return Err(AppError::InvalidInput(format!(
			"`{key}` is set by both --env and --env-secret"
		)));
	}

	for (flag, probe) in [
		("--startup-probe-port", &command.startup_probe),
		("--liveness-probe-port", &command.liveness_probe),
	] {
		if let Some(probe) = probe &&
			!command.port.contains_key(&StringifiedU16::new(probe.port))
		{
			return Err(AppError::InvalidInput(format!(
				"{} isn't one of the ports given with --port",
				probe.port
			))
			.for_flag(flag));
		}
	}

	if let Some(path) = command.volume.iter().flatten().find(|path| {
		path.len() > MAX_VOLUME_PATH_LENGTH ||
			!path.starts_with('/') ||
			path.split('/')
				.skip(1)
				.any(|segment| ["", ".", ".."].contains(&segment))
	}) {
		return Err(AppError::InvalidInput(format!(
			"`{path}` isn't an absolute path without a trailing `/`, `.` or `..`"
		))
		.for_flag("--volume"));
	}

	Ok(())
}

impl Command for CreateDeployment {
	type Context = WorkspaceContext;
	type Output = Output<CreateDeploymentResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if let Some(reference) = inputs.image.get().cloned() {
			let (image, tag) = match reference.rsplit_once(':') {
				Some((image, tag)) if !tag.contains('/') => (image, Some(tag)),
				_ => (reference.as_str(), None),
			};

			if let Some(tag) = tag {
				if inputs.tag.is_given() {
					return Err(AppError::InvalidInput(
						"its tag can't be given with --tag".to_string(),
					)
					.for_flag("--image"));
				}

				inputs.tag.set(tag.to_string());
			}

			let image = match image.split_once('/') {
				Some((registry, image))
					if registry.contains(['.', ':']) || registry == "localhost" =>
				{
					if inputs.registry.is_given() {
						return Err(AppError::InvalidInput(
							"its registry can't be given with --registry".to_string(),
						)
						.for_flag("--image"));
					}

					inputs.registry.set(registry.to_string());

					image
				}
				_ => image,
			};

			if inputs.registry.get() == Some(&PatrRegistry.to_string()) {
				if inputs.repository.is_given() {
					return Err(AppError::InvalidInput(
						"its repository can't be given with --repository".to_string(),
					)
					.for_flag("--image"));
				}

				let repository = match image.split_once('/') {
					Some((workspace, repository))
						if workspace.parse::<Uuid>().ok() == Some(ctx.workspace_id) =>
					{
						repository
					}
					_ => image,
				};

				inputs.repository.set_labelled(
					crate::tui::resolve::<ContainerRepository>(ctx, &(), repository)
						.await
						.map_err(|error| error.for_flag("--image"))?,
					repository.to_string(),
				);
				inputs.image.clear();
			} else {
				inputs.image.set(image.to_string());
			}
		}

		if inputs.registry.get() == Some(&PatrRegistry.to_string()) &&
			inputs.repository.get().is_none() &&
			ctx.interactable()
		{
			crate::tui::search::<ContainerRepository>(
				ctx,
				&(),
				"The repository the image is in",
				&mut inputs.repository,
				false,
			)
			.await?;
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			name,
			registry,
			repository,
			image,
			tag,
			deploy_on_push,
			runner,
			min_horizontal_scale,
			max_horizontal_scale,
			port,
			env,
			env_secret,
			env_file,
			startup_probe,
			liveness_probe,
			config_mount,
			volume,
			deploy_on_create,
		} = self;

		let registry = match (repository, image) {
			(Some(repository_id), _) => DeploymentRegistry::PatrRegistry {
				registry: PatrRegistry,
				repository_id,
			},
			(None, Some(image_name)) => DeploymentRegistry::ExternalRegistry {
				registry,
				image_name,
			},
			(None, None) => {
				return Err(AppError::InvalidInput(
					"--repository or --image is needed".to_string(),
				));
			}
		};

		let mut environment_variables = BTreeMap::new();

		if let Some(path) = env_file {
			let contents = std::fs::read_to_string(&path).map_err(|error| {
				AppError::InvalidInput(format!("`{}` can't be read: {error}", path.display()))
					.for_flag("--env-file")
			})?;

			for (key, value) in parse_env_file(&contents, &path)? {
				environment_variables.insert(key, EnvironmentVariableValue::String(value));
			}
		}

		environment_variables.extend(
			env.into_iter()
				.map(|(key, value)| (key, EnvironmentVariableValue::String(value))),
		);

		for (key, secret) in env_secret {
			let from_secret = crate::tui::resolve::<Secret>(ctx, &(), &secret)
				.await
				.map_err(|error| error.for_flag("--env-secret"))?;

			environment_variables.insert(key, EnvironmentVariableValue::Secret { from_secret });
		}

		let config_mounts = config_mount
			.into_iter()
			.map(|(path, file)| {
				let contents = std::fs::read(&file).map_err(|error| {
					AppError::InvalidInput(format!("`{}` can't be read: {error}", file.display()))
						.for_flag("--config-mount")
				})?;

				if contents.len() > MAX_CONFIG_MOUNT_SIZE {
					return Err(AppError::InvalidInput(format!(
						"`{}` is larger than 1 MB",
						file.display()
					))
					.for_flag("--config-mount"));
				}

				Ok((path, Base64String::from(contents)))
			})
			.collect::<Result<BTreeMap<_, _>, AppError>>()?;

		let response = make_request(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: name.clone(),
					registry,
					image_tag: tag,
					runner,
					machine_type: MACHINE_TYPE
						.parse::<Uuid>()
						.map_err(|error| AppError::ParseError(error.to_string()))?,
					running_details: DeploymentRunningDetails {
						deploy_on_push,
						min_horizontal_scale,
						max_horizontal_scale,
						ports: port,
						environment_variables,
						startup_probe: startup_probe
							.map(|Probe { port, path }| DeploymentProbe { port, path }),
						liveness_probe: liveness_probe
							.map(|Probe { port, path }| DeploymentProbe { port, path }),
						config_mounts,
						volumes: volume
							.into_iter()
							.flatten()
							.map(|path| (path, VolumeConfig {}))
							.collect(),
					},
					deploy_on_create,
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!("Deployment `{name}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
