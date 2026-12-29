use models::api::workspace::deployment::{deploy_history::*, *};

use super::super::{find_deploy, list_deploy_history, short_digest};
use crate::prelude::*;

/// Delete an image from the history of a deployment
#[derive(Command)]
pub struct DeleteDeployHistory {
	/// The deployment to delete the image from the history of
	#[tui(search = Deployment, short = 'd')]
	pub deployment: Uuid,
	/// The digest of the image to delete, or the start of it, as `deployment
	/// history list` prints it
	#[tui(search = DeploymentDeployHistory, scope = deployment, positional)]
	pub digest: String,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteDeployHistory {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			digest,
			yes,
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

		let deploy = find_deploy(list_deploy_history(ctx, deployment_id).await?, &digest)
			.map_err(|error| error.for_flag("<DIGEST>"))?;

		ctx.confirm(
			&format!(
				"Are you sure you want to delete the image `{}`{} from the history of `{}` in \
				 the workspace `{}`?",
				short_digest(&deploy.image_digest),
				if deployment.current_live_digest.as_ref() == Some(&deploy.image_digest) {
					", which is the one it runs now,"
				} else {
					""
				},
				deployment.name,
				ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteDeploymentDeployHistoryRequest>::builder()
				.path(DeleteDeploymentDeployHistoryPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
					image_digest: deploy.image_digest.clone(),
				})
				.headers(DeleteDeploymentDeployHistoryRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!(
				"Deleted the image `{}` from the history of `{}`",
				deploy.image_digest, deployment.name
			),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
