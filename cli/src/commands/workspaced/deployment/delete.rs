use models::api::workspace::deployment::*;

use crate::prelude::*;

/// Delete a deployment
#[derive(Command)]
pub struct DeleteDeployment {
	/// The deployment to delete
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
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

		ctx.confirm(
			&format!(
				"Are you sure you want to delete `{}` from the workspace `{}`?",
				deployment.name, ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteDeploymentRequest>::builder()
				.path(DeleteDeploymentPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.headers(DeleteDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted deployment `{}` successfully", deployment.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
