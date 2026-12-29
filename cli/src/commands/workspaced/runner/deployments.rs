use std::{collections::HashMap, path::PathBuf};

use comfy_table::Table;
use common::prelude::RunnerSettings;
use docker::prelude::DockerSettings;
use models::api::workspace::{container_registry::*, deployment::*, runner::*};

use crate::{
	context::{AuthFlags, WorkspaceFlags},
	prelude::*,
};

/// List the deployments assigned to a runner
#[derive(Command)]
pub struct ListRunnerDeployments {
	/// Path to the runner config file (defaults to standard location)
	#[tui(text, short = 'c')]
	pub config: Option<String>,
	/// List deployments for a specific runner by name or id. When set, the
	/// CLI's session token is used instead of the local runner config.
	#[tui(text, short = 'r')]
	pub runner: Option<String>,
	/// The workspace of `--runner`, by ID or name, instead of the current one
	#[tui(text, short = 'w', env = "PATR_WORKSPACE")]
	pub workspace: Option<String>,
}

impl Command for ListRunnerDeployments {
	type Context = LocalContext;
	type Output = Output<ListDeploymentResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			config,
			runner,
			workspace,
		} = self;

		let (instance, workspace_id, runner_id, token) = if let Some(runner) = runner {
			let ctx = WorkspaceContext::build(
				WorkspaceFlags {
					auth: AuthFlags { token: None },
					workspace,
				},
				ctx.clone(),
			)
			.await?;

			let runner_id = crate::tui::resolve::<Runner>(&ctx, &(), &runner)
				.await
				.map_err(|error| error.for_flag("--runner"))?;

			(
				ctx.instance.clone(),
				ctx.workspace_id,
				runner_id,
				ctx.actor.token().clone(),
			)
		} else {
			let config_path = config
				.map(PathBuf::from)
				.unwrap_or_else(crate::utils::runner_config_path);

			let config_str = std::fs::read_to_string(&config_path).map_err(|e| {
				AppError::RunnerError(format!(
					"Failed to read config file at {}: {e}",
					config_path.display()
				))
			})?;

			let config = serde_json::from_str::<RunnerSettings<DockerSettings>>(&config_str)
				.map_err(|e| AppError::RunnerError(format!("Failed to parse config: {e}")))?;

			super::check_runner_instance(ctx, &config.instance)?;

			(
				config.instance,
				config.workspace_id,
				config.runner_id,
				config.api_token,
			)
		};

		let deployments = every_page(async |page| {
			let response = make_request(
				&instance,
				ApiRequest::<ListDeploymentRequest>::builder()
					.path(ListDeploymentPath { workspace_id })
					.headers(ListDeploymentRequestHeaders {
						authorization: token.clone(),
						user_agent: constants::USER_AGENT,
					})
					.query(ListResourceQuery {
						page,
						count: ListResourceQuery::DEFAULT_PAGE_SIZE,
						search: Default::default(),
						sort: Default::default(),
						additional_query: (),
					})
					.build(),
			)
			.await?;

			Ok((response.body.deployments, response.headers.total_count.0))
		})
		.await?
		.into_iter()
		.filter(|d| d.runner == runner_id)
		.collect::<Vec<_>>();

		let mut formatted_deployments = Vec::with_capacity(deployments.len());
		let mut runner_names = HashMap::<Uuid, String>::new();

		for deployment in &deployments {
			let runner_name = if let Some(name) = runner_names.get(&deployment.runner) {
				name.clone()
			} else {
				let name = make_request(
					&instance,
					ApiRequest::<GetRunnerInfoRequest>::builder()
						.path(GetRunnerInfoPath {
							workspace_id,
							runner_id: deployment.runner,
						})
						.headers(GetRunnerInfoRequestHeaders {
							authorization: token.clone(),
							user_agent: constants::USER_AGENT,
						})
						.build(),
				)
				.await?
				.body
				.runner
				.data
				.name;

				runner_names.insert(deployment.runner, name.clone());

				name
			};

			let image_name = match &deployment.registry {
				DeploymentRegistry::Internal { repository_id } => {
					let repo_name = make_request::<GetContainerRepositoryInfoRequest>(
						&instance,
						ApiRequest::builder()
							.path(GetContainerRepositoryInfoPath {
								workspace_id,
								repository_id: *repository_id,
							})
							.headers(GetContainerRepositoryInfoRequestHeaders {
								authorization: token.clone(),
								user_agent: constants::USER_AGENT,
							})
							.build(),
					)
					.await?
					.body
					.repository
					.name;

					format!(
						"{}/{}/{}:{}",
						instance.registry(),
						workspace_id,
						repo_name,
						deployment.image_tag
					)
				}
				DeploymentRegistry::External {
					registry,
					image_name,
				} => {
					format!(
						"{}{}:{}",
						if registry != "docker.io" {
							format!("{registry}/")
						} else {
							Default::default()
						},
						image_name,
						deployment.data.image_tag
					)
				}
			};

			formatted_deployments.push([
				deployment.id.to_string(),
				deployment.name.clone(),
				image_name,
				runner_name,
				match deployment.status {
					DeploymentStatus::Observed(ObservedDeploymentStatus::Running) => "✅ Running",
					DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying) => {
						"🟡 Deploying"
					}
					DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped) => "🟧 Stopped",
					DeploymentStatus::Observed(ObservedDeploymentStatus::Errored) => "❌ Errored",
					DeploymentStatus::Unreachable => "❓ Runner offline",
					DeploymentStatus::Observed(ObservedDeploymentStatus::Crashing) => "💥 Crashing",
					DeploymentStatus::Observed(ObservedDeploymentStatus::HealthCheckFailing) => {
						"🩺 Health check failing"
					}
					DeploymentStatus::Observed(ObservedDeploymentStatus::ImagePullFailed) => {
						"📦 Image pull failed"
					}
					DeploymentStatus::Observed(ObservedDeploymentStatus::InvalidArchitecture) => {
						"🧩 Invalid architecture"
					}
					DeploymentStatus::Stopping => "🟠 Stopping",
					DeploymentStatus::Observed(ObservedDeploymentStatus::Unknown) => "❔ Unknown",
				}
				.to_owned(),
				deployment
					.current_live_digest
					.clone()
					.unwrap_or_else(|| "-".to_string()),
			]);
		}

		Ok(Output {
			text: Table::new()
				.set_header([
					"ID",
					"Name",
					"Image",
					"Runner",
					"Status",
					"Current Image ID",
				])
				.add_rows(formatted_deployments)
				.to_string(),
			json: ListDeploymentResponse { deployments },
		})
	}
}
