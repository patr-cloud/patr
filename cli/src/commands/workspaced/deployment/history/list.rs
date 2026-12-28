use comfy_table::Table;
use models::api::workspace::deployment::{deploy_history::*, *};

use super::super::{list_deploy_history, short_digest};
use crate::prelude::*;

/// List the images a deployment ran before
#[derive(Command)]
pub struct ListDeployHistory {
	/// The deployment to list the history of
	#[tui(search = Deployment, short = 'd')]
	pub deployment: Uuid,
}

impl Command for ListDeployHistory {
	type Context = WorkspaceContext;
	type Output = Output<ListDeploymentDeployHistoryResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
		} = self;

		let deployment = make_request(
			&ctx.instance,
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
		.body
		.deployment
		.data;

		let deploys = list_deploy_history(ctx, deployment_id).await?;

		let formatted_rows = deploys
			.iter()
			.map(|deploy| {
				[
					short_digest(&deploy.image_digest).to_string(),
					deploy.created.to_string(),
					if deployment.current_live_digest.as_ref() == Some(&deploy.image_digest) {
						"live".to_string()
					} else {
						String::new()
					},
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["Digest", "Deployed", "Live"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListDeploymentDeployHistoryResponse { deploys },
		})
	}
}
