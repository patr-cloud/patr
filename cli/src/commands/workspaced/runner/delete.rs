use models::api::workspace::runner::*;

use crate::prelude::*;

/// Delete a runner from the workspace
#[derive(Command)]
pub struct DeleteRunner {
	/// The runner to delete
	#[tui(search = Runner, positional)]
	pub runner: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteRunner {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			runner: runner_id,
			yes,
		} = self;

		let runner = make_request(
			&ctx.instance,
			ApiRequest::<GetRunnerInfoRequest>::builder()
				.path(GetRunnerInfoPath {
					workspace_id: ctx.workspace_id,
					runner_id,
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
		.data;

		ctx.confirm(
			&format!(
				"Are you sure you want to delete the runner `{}` from the workspace `{}`?",
				runner.name, ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteRunnerRequest>::builder()
				.path(DeleteRunnerPath {
					workspace_id: ctx.workspace_id,
					runner_id,
				})
				.headers(DeleteRunnerRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted runner `{}` successfully", runner.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
