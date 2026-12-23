use std::{
	collections::BTreeMap,
	fmt::{self, Display, Formatter},
	path::PathBuf,
};

use inquire::{Confirm, Select, Text, validator::Validation};
use models::api::workspace::{container_registry::*, deployment::*, runner::*, secret::*};

use super::{
	check_volume_path,
	check_wait,
	read_config_mount,
	read_env_file,
	resolve_env_secret,
	wait_for_status,
};
use crate::{prelude::*, tui::Input};

/// The machine type every deployment is created with, which is the one the
/// dashboard creates them with
const MACHINE_TYPE: &str = "b3cf3771fa394281bfdfeb2e65a061b6";
/// The registry of Docker Hub
const DOCKER_HUB: &str = "docker.io";
/// How much of the value of an environment variable is shown on the list of
/// them, in characters, so that a long one keeps to its line
const MAX_SHOWN_VALUE_LENGTH: usize = 60;

/// Where `deployment create` offers to take the image from when it asks
#[derive(Clone, Copy)]
enum ImageSource {
	/// A repository of the workspace in the Patr registry
	PatrRegistry,
	/// An image on Docker Hub
	DockerHub,
	/// An image that is written with its registry
	AnotherRegistry,
}

impl Display for ImageSource {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::PatrRegistry => "Patr registry",
			Self::DockerHub => "Docker Hub",
			Self::AnotherRegistry => "Another registry",
		})
	}
}

/// A row of the list that `deployment create` asks for the environment
/// variables on: the ones that are set, and below them what can be done
#[derive(Clone, PartialEq)]
enum VariableChoice {
	/// A variable that is set, which picking asks whether to remove
	Variable {
		/// The name of the variable
		key: String,
		/// What it is shown as: with its value, or the secret it comes from
		shown: String,
	},
	/// Adds a variable with a value
	Add,
	/// Adds a variable that comes from a secret
	AddFromSecret,
	/// Adds the variables that a dotenv file holds
	Import,
	/// Leaves the list
	Done,
}

impl Display for VariableChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Variable { shown, .. } => shown,
			Self::Add => "+ Add one",
			Self::AddFromSecret => "+ Add one from a secret",
			Self::Import => "+ Import from a file",
			Self::Done => "Done",
		})
	}
}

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
///
/// On a terminal, a deployment that is given without its name, its image or
/// its runner is asked for, along with its ports and its environment
/// variables.
#[derive(Command)]
#[command(validate = check, form = false)]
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
		validate = super::at_least_one,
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
	/// Wait until the deployment is running
	///
	/// It waits whatever status the deployment goes through on the way, for
	/// up to `--timeout`.
	#[tui(flag)]
	pub wait: bool,
	/// The most seconds `--wait` waits for, after which the command fails
	/// (defaults to 300)
	#[tui(number, default = 300, validate = at_least_one_second)]
	pub timeout: u64,
	/// Let `--wait` wait for as long as it takes
	#[tui(flag)]
	pub no_timeout: bool,
}

/// Refuses a maximum scale that is below the minimum, an image that doesn't
/// go with its registry, a variable that is set twice, a probe of a port that
/// isn't exposed, a volume at a path that can't hold one, and waiting for a
/// deployment that isn't started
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

	for path in command.volume.iter().flatten() {
		check_volume_path(path)?;
	}

	if command.wait && !command.deploy_on_create {
		return Err(AppError::InvalidInput(
			"there is nothing to wait for with --no-deploy-on-create, which leaves the \
			 deployment stopped"
				.to_string(),
		)
		.for_flag("--wait"));
	}

	Ok(())
}

/// Splits an image into its registry and the rest of it, when it starts with
/// one: a host with a `.` or a port in it, or `localhost`
fn split_registry(image: &str) -> Option<(&str, &str)> {
	image
		.split_once('/')
		.filter(|(registry, _)| registry.contains(['.', ':']) || *registry == "localhost")
}

/// Splits what `--image` holds into the registry, the image and the tag that
/// it names, and looks its repository up when the registry is the Patr
/// registry. It says whether the image named its tag.
async fn split_image(
	inputs: &mut Inputs<CreateDeployment>,
	ctx: &WorkspaceContext,
) -> Result<bool, AppError> {
	let Some(reference) = inputs.image.get().cloned() else {
		return Ok(false);
	};

	let (image, tag) = match reference.rsplit_once(':') {
		Some((image, tag)) if !tag.contains('/') => (image, Some(tag)),
		_ => (reference.as_str(), None),
	};

	if let Some(tag) = tag {
		if inputs.tag.is_given() {
			return Err(
				AppError::InvalidInput("its tag can't be given with --tag".to_string())
					.for_flag("--image"),
			);
		}

		inputs.tag.set(tag.to_string());
	}

	let image = match split_registry(image) {
		Some((registry, image)) => {
			if inputs.registry.is_given() {
				return Err(AppError::InvalidInput(
					"its registry can't be given with --registry".to_string(),
				)
				.for_flag("--image"));
			}

			inputs.registry.set(registry.to_string());

			image
		}
		None => image,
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

	Ok(tag.is_some())
}

/// Asks which image to run, when neither `--repository` nor `--image` says:
/// where it is first, unless `--registry` says that, and then a repository
/// picked from the Patr registry's, or an image written as `--image` takes
/// one. A workspace with no repository goes back to the first question with
/// that said. It says whether the image named its tag.
async fn ask_image(
	inputs: &mut Inputs<CreateDeployment>,
	ctx: &WorkspaceContext,
) -> Result<bool, AppError> {
	let patr = PatrRegistry.to_string();

	match inputs.registry.get() {
		Some(registry) if *registry == patr => {
			crate::tui::search::<ContainerRepository>(
				ctx,
				&(),
				"Repository",
				&mut inputs.repository,
				false,
			)
			.await?;

			return match inputs.repository.get() {
				Some(_) => Ok(false),
				None => Err(AppError::Aborted),
			};
		}
		Some(_) => {}
		None => {
			let mut help = None::<String>;

			loop {
				let mut select = Select::new(
					"Where is the image?",
					vec![
						ImageSource::PatrRegistry,
						ImageSource::DockerHub,
						ImageSource::AnotherRegistry,
					],
				)
				.without_filtering();
				if let Some(help) = &help {
					select = select.with_help_message(help);
				}

				match select.prompt()? {
					ImageSource::PatrRegistry => {
						let picked = crate::tui::search::<ContainerRepository>(
							ctx,
							&(),
							"Repository",
							&mut inputs.repository,
							true,
						)
						.await;

						match picked {
							Ok(true) => {
								inputs.registry.set(patr);

								return Ok(false);
							}
							Ok(false) => help = None,
							Err(AppError::InvalidInput(_)) => {
								help = Some(format!(
									"The workspace `{}` has no repository in the Patr registry yet",
									ctx.workspace_name
								));
							}
							Err(error) => return Err(error),
						}
					}
					ImageSource::DockerHub => {
						inputs.registry.set(DOCKER_HUB.to_string());

						break;
					}
					ImageSource::AnotherRegistry => break,
				}
			}
		}
	}

	let registry = inputs.registry.get().cloned();
	let help = match &registry {
		Some(registry) => format!("An image in {registry}, such as org/app or org/app:v2"),
		None => "With its registry, such as ghcr.io/org/app or ghcr.io/org/app:v2".to_string(),
	};

	let image = Text::new("Image")
		.with_help_message(&help)
		.with_validator(move |given: &str| {
			Ok(if given.is_empty() {
				Validation::Invalid("Enter the image".into())
			} else if registry.is_none() && split_registry(given).is_none() {
				Validation::Invalid("Start it with its registry, as in ghcr.io/org/app".into())
			} else {
				Validation::Valid
			})
		})
		.prompt()?;

	inputs.image.set(image);

	split_image(inputs, ctx).await
}

/// Asks for the name of an environment variable to add, which can't be one
/// that is set already. It has none when the question is left.
fn ask_variable_name(
	variables: &BTreeMap<String, EnvironmentVariableValue>,
) -> Result<Option<String>, AppError> {
	Ok(Text::new("Variable name")
		.with_validator(|given: &str| {
			Ok(
				if given.is_empty() || given.contains(|c: char| c == '=' || c.is_whitespace()) {
					Validation::Invalid("Enter a name without spaces or `=`".into())
				} else if variables.contains_key(given) {
					Validation::Invalid(
						format!("`{given}` is already set. Pick it on the list to remove it")
							.into(),
					)
				} else {
					Validation::Valid
				},
			)
		})
		.prompt_skippable()?)
}

/// Asks for the environment variables, on a list of the ones that are set so
/// far, each with its value or the secret it comes from. Below them it offers to add one with a
/// value, to add one from a secret picked from the workspace's, and to import the ones a dotenv
/// file holds, which leaves the ones that are set as they are. Picking a variable
/// asks whether to remove it. A name is only ever set once, so a variable
/// either has a value or comes from a secret.
async fn ask_variables(
	inputs: &mut Inputs<CreateDeployment>,
	ctx: &WorkspaceContext,
) -> Result<(), AppError> {
	let mut variables = BTreeMap::<String, EnvironmentVariableValue>::new();
	let mut secrets = BTreeMap::<Uuid, String>::new();
	let mut last = VariableChoice::Add;
	let mut help = None::<String>;

	loop {
		let mut options = variables
			.iter()
			.map(|(key, value)| VariableChoice::Variable {
				key: key.clone(),
				shown: match value {
					EnvironmentVariableValue::String(value)
						if value.chars().count() > MAX_SHOWN_VALUE_LENGTH =>
					{
						format!(
							"{key}={}…",
							value
								.chars()
								.take(MAX_SHOWN_VALUE_LENGTH)
								.collect::<String>()
						)
					}
					EnvironmentVariableValue::String(value) => format!("{key}={value}"),
					EnvironmentVariableValue::Secret { from_secret } => format!(
						"{key} (from secret `{}`)",
						secrets
							.get(from_secret)
							.map(String::as_str)
							.unwrap_or_default()
					),
				},
			})
			.collect::<Vec<_>>();
		options.extend([
			VariableChoice::Add,
			VariableChoice::AddFromSecret,
			VariableChoice::Import,
			VariableChoice::Done,
		]);
		let cursor = options
			.iter()
			.position(|option| *option == last)
			.unwrap_or_default();

		let mut select = Select::new("Environment variables", options)
			.without_filtering()
			.with_starting_cursor(cursor);
		if let Some(help) = &help {
			select = select.with_help_message(help);
		}

		let Some(picked) = select.prompt_skippable()? else {
			break;
		};
		help = None;

		if !matches!(picked, VariableChoice::Variable { .. }) {
			last = picked.clone();
		}

		match picked {
			VariableChoice::Variable { key, .. } => {
				if Confirm::new(&format!("Remove `{key}`?"))
					.with_default(false)
					.prompt_skippable()? ==
					Some(true)
				{
					variables.remove(&key);
				}
			}
			VariableChoice::Add => {
				let Some(key) = ask_variable_name(&variables)? else {
					continue;
				};
				let Some(value) = Text::new(&format!("Value of {key}")).prompt_skippable()? else {
					continue;
				};

				variables.insert(key, EnvironmentVariableValue::String(value));
			}
			VariableChoice::AddFromSecret => {
				let mut secret = Input::new(None);

				match crate::tui::search::<Secret>(ctx, &(), "Secret", &mut secret, true).await {
					Ok(_) => {}
					Err(AppError::InvalidInput(_)) => {
						help = Some(format!(
							"The workspace `{}` has no secret yet",
							ctx.workspace_name
						));

						continue;
					}
					Err(error) => return Err(error),
				}

				let (Some(name), Some(from_secret)) = (secret.shown(), secret.into_value()) else {
					continue;
				};
				let Some(key) = ask_variable_name(&variables)? else {
					continue;
				};

				secrets.insert(from_secret, name);
				variables.insert(key, EnvironmentVariableValue::Secret { from_secret });
			}
			VariableChoice::Import => {
				let mut file = Input::new(None);
				crate::tui::file("File", &mut file)?;

				let Some(file) = file.into_value() else {
					continue;
				};

				match read_env_file(&file) {
					Ok(read) => {
						let read = read.into_iter().collect::<BTreeMap<_, _>>();
						let found = read.len();
						let before = variables.len();

						for (key, value) in read {
							variables
								.entry(key)
								.or_insert(EnvironmentVariableValue::String(value));
						}

						let imported = variables.len() - before;

						help = Some(match found - imported {
							0 => format!("Imported {imported} from `{}`", file.display()),
							1 => format!(
								"Imported {imported} from `{}`. 1 was already set, and is left as \
								 it is",
								file.display()
							),
							left => format!(
								"Imported {imported} from `{}`. {left} were already set, and are \
								 left as they are",
								file.display()
							),
						});
					}
					Err(AppError::InvalidInput(message)) => help = Some(message),
					Err(error) => return Err(error),
				}
			}
			VariableChoice::Done => break,
		}
	}

	let mut env = BTreeMap::new();
	let mut env_secret = BTreeMap::new();

	for (key, value) in variables {
		match value {
			EnvironmentVariableValue::String(value) => {
				env.insert(key, value);
			}
			EnvironmentVariableValue::Secret { from_secret } => {
				env_secret.insert(key, from_secret.to_string());
			}
		}
	}

	if !env.is_empty() {
		inputs.env.set(env);
	}
	if !env_secret.is_empty() {
		inputs.env_secret.set(env_secret);
	}

	Ok(())
}

impl Command for CreateDeployment {
	type Context = WorkspaceContext;
	type Output = Output<CreateDeploymentResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		check_wait(&inputs.wait, &inputs.timeout, &inputs.no_timeout)?;

		let mut tagged = split_image(inputs, ctx).await?;

		if !ctx.interactable() ||
			inputs.name.get().is_some() &&
				inputs.registry.get().is_some() &&
				(inputs.repository.get().is_some() || inputs.image.get().is_some()) &&
				inputs.runner.get().is_some()
		{
			return Ok(());
		}

		if inputs.name.get().is_none() {
			crate::tui::text("Name", &mut inputs.name)?;

			if inputs.name.get().is_none() {
				return Err(AppError::Aborted);
			}
		}

		if inputs.repository.get().is_some() {
			if inputs.registry.get().is_none() {
				inputs.registry.set(PatrRegistry.to_string());
			}
		} else if inputs.image.get().is_none() {
			tagged = ask_image(inputs, ctx).await?;
		} else if inputs.registry.get().is_none() {
			let registry = Text::new("Registry")
				.with_help_message("The registry the image is in, such as docker.io or ghcr.io")
				.with_validator(|given: &str| {
					Ok(if given.is_empty() {
						Validation::Invalid("Enter the registry".into())
					} else {
						Validation::Valid
					})
				})
				.prompt()?;

			inputs.registry.set(registry);
		}

		if !inputs.tag.is_given() && !tagged {
			crate::tui::text("Tag", &mut inputs.tag)?;

			if inputs.tag.get().is_none() {
				inputs.tag.set("latest".to_string());
			}
		}

		if inputs.runner.get().is_none() {
			crate::tui::search::<Runner>(ctx, &(), "Runner", &mut inputs.runner, false).await?;

			if inputs.runner.get().is_none() {
				return Err(AppError::Aborted);
			}
		}

		if !inputs.port.is_given() {
			let mut ports = BTreeMap::new();

			loop {
				let port = Text::new(
					if ports.is_empty() {
						"HTTP port to expose (empty for none)"
					} else {
						"Another HTTP port to expose (empty for no more)"
					},
				)
				.with_validator(|given: &str| {
					Ok(if given.is_empty() || given.parse::<u16>().is_ok() {
						Validation::Valid
					} else {
						Validation::Invalid("Enter a port, from 0 to 65535".into())
					})
				})
				.prompt()?;

				let Ok(port) = port.parse::<u16>() else {
					break;
				};

				ports.insert(StringifiedU16::new(port), ExposedPortType::Http);
			}

			if !ports.is_empty() {
				inputs.port.set(ports);
			}
		}

		if !inputs.env.is_given() && !inputs.env_secret.is_given() && !inputs.env_file.is_given() {
			ask_variables(inputs, ctx).await?;
		}

		if !inputs.deploy_on_create.is_given() {
			inputs
				.deploy_on_create
				.set(ctx.ask("Start the deployment now?", true)?);
		}

		if inputs.deploy_on_create.get() == Some(&true) && !inputs.wait.is_given() {
			inputs
				.wait
				.set(ctx.ask("Monitor the deployment till it's running?", true)?);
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
			wait,
			timeout,
			no_timeout,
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
			for (key, value) in
				read_env_file(&path).map_err(|error| error.for_flag("--env-file"))?
			{
				environment_variables.insert(key, EnvironmentVariableValue::String(value));
			}
		}

		environment_variables.extend(
			env.into_iter()
				.map(|(key, value)| (key, EnvironmentVariableValue::String(value))),
		);

		for (key, secret) in env_secret {
			let from_secret = resolve_env_secret(ctx, &key, &secret).await?;

			environment_variables.insert(key, EnvironmentVariableValue::Secret { from_secret });
		}

		let config_mounts = config_mount
			.into_iter()
			.map(|(path, file)| Ok((path, read_config_mount(&file)?)))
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

		if wait {
			wait_for_status(
				ctx,
				response.id.id,
				&[DeploymentStatus::Observed(
					ObservedDeploymentStatus::Running,
				)],
				(!no_timeout).then_some(timeout),
			)
			.await?;

			return Ok(Output {
				text: format!(
					"Deployment `{name}` created with ID `{}`, and is running",
					response.id.id
				),
				json: response,
			});
		}

		Ok(Output {
			text: format!("Deployment `{name}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
