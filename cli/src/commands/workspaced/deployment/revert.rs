use models::api::workspace::deployment::{deploy_history::*, *};

use super::{find_deploy, list_deploy_history, short_digest};
use crate::prelude::*;

/// Revert a deployment to an image it ran before
#[derive(Command)]
pub struct RevertDeployment {
	/// The deployment to revert
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// The digest of the image to go back to, or the start of it, as
	/// `deployment history list` prints it
	#[tui(search = DeploymentDeployHistory, scope = deployment, alias = "digest")]
	pub to: String,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for RevertDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			to,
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

		let deploy = find_deploy(list_deploy_history(ctx, deployment_id).await?, &to)
			.map_err(|error| error.for_flag("--to"))?;

		ctx.confirm(
			&format!(
				"Are you sure you want to revert `{}` in the workspace `{}` to the image `{}`, \
				 deployed {}? It replaces what is running.",
				deployment.name,
				ctx.workspace_name,
				short_digest(&deploy.image_digest),
				deploy.created
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
					image_digest: deploy.image_digest.clone(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!(
				"Revert requested. `{}` goes back to the image `{}`.",
				deployment.name, deploy.image_digest
			),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
