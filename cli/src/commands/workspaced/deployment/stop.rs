use models::api::workspace::{deployment::*, runner::*};

use crate::prelude::*;

/// Stop a deployment
#[derive(Command)]
pub struct StopDeployment {
	/// The deployment to stop
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
}

impl Command for StopDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
		} = self;

		let deployment = make_request(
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

		let runner = match make_request(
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
		.await
		.map_err(AppError::from)
		{
			Ok(response) => Some(response.body.runner.data),
			Err(AppError::ApiError {
				error: ErrorType::Unauthorized,
				..
			}) => None,
			Err(err) => return Err(err),
		};

		make_request(
			ApiRequest::<StopDeploymentRequest>::builder()
				.path(StopDeploymentPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.headers(StopDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: match runner {
				Some(runner) if runner.connected => format!(
					concat!(
						"Stop requested. The runner \"{}\" will shut down \"{}\". ",
						"Its volumes are kept.",
					),
					runner.name, deployment.name
				),
				Some(runner) => format!(
					concat!(
						"Stop requested. The runner \"{}\" is offline, so \"{}\" will ",
						"stop once it reconnects.",
					),
					runner.name, deployment.name
				),
				None => "Stop requested.".to_string(),
			},
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
