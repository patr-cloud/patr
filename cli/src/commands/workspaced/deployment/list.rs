use std::collections::HashMap;

use comfy_table::Table;
use models::api::workspace::{container_registry::*, deployment::*, runner::*};

use crate::prelude::*;

/// List all deployments in the workspace
#[derive(Command)]
pub struct ListDeployments {}

impl Command for ListDeployments {
	type Context = WorkspaceContext;
	type Output = Output<ListDeploymentResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let deployments = every_page(async |page| {
			let response = make_request(
				&ctx.instance,
				ApiRequest::<ListDeploymentRequest>::builder()
					.path(ListDeploymentPath {
						workspace_id: ctx.workspace_id,
					})
					.headers(ListDeploymentRequestHeaders {
						authorization: ctx.actor.token().clone(),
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
		.await?;

		let mut formatted_deployments = Vec::with_capacity(deployments.len());
		let mut runners = HashMap::<Uuid, String>::new();

		for deployment in &deployments {
			let runner_name = if let Some(name) = runners.get(&deployment.runner) {
				name.clone()
			} else {
				let name = make_request(
					&ctx.instance,
					ApiRequest::<GetRunnerInfoRequest>::builder()
						.path(GetRunnerInfoPath {
							workspace_id: ctx.workspace_id,
							runner_id: deployment.runner,
						})
						.headers(GetRunnerInfoRequestHeaders {
							authorization: ctx.actor.token().clone(),
							user_agent: constants::USER_AGENT,
						})
						.build(),
				)
				.await?
				.body
				.runner
				.data
				.name;

				runners.insert(deployment.runner, name.clone());

				name
			};

			let image_name = match &deployment.registry {
				DeploymentRegistry::Internal { repository_id } => {
					let repo_name = make_request::<GetContainerRepositoryInfoRequest>(
						&ctx.instance,
						ApiRequest::builder()
							.path(GetContainerRepositoryInfoPath {
								workspace_id: ctx.workspace_id,
								repository_id: *repository_id,
							})
							.headers(GetContainerRepositoryInfoRequestHeaders {
								authorization: ctx.actor.token().clone(),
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
						ctx.instance.registry(),
						ctx.workspace_id,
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
