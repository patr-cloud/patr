use std::collections::BTreeMap;

use models::api::workspace::{container_registry::*, deployment::*, runner::*};

use crate::prelude::*;

/// The machine type every deployment is created with, which is the one the
/// dashboard creates them with
const MACHINE_TYPE: &str = "b3cf3771fa394281bfdfeb2e65a061b6";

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
	/// Start the deployment once it is created
	#[tui(flag, default = true, env = "PATR_DEPLOYMENT_DEPLOY_ON_CREATE")]
	pub deploy_on_create: bool,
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

/// Refuses a maximum scale that is below the minimum, and an image that
/// doesn't go with its registry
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
				"--repository need --registry to be `{PatrRegistry}`"
			)));
		}
		if command.repository.is_some() {
			return Err(AppError::InvalidInput(format!(
				"Only Patr's in-build registry (--registry {PatrRegistry}) supports --deploy-on-push"
			)));
		}
		if command.image.is_none() {
			return Err(AppError::InvalidInput(
				"--image is needed with a registry that isn't the Patr registry".to_string(),
			));
		}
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
						environment_variables: env
							.into_iter()
							.map(|(key, value)| (key, EnvironmentVariableValue::String(value)))
							.collect(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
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
