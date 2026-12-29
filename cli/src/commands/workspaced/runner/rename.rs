use models::api::workspace::runner::*;

use crate::prelude::*;

/// Rename a runner
#[derive(Command)]
pub struct RenameRunner {
	/// The runner to rename
	#[tui(search = Runner, positional)]
	pub runner: Uuid,
	/// New name of the runner
	#[tui(text, positional)]
	pub new_name: String,
}

impl Command for RenameRunner {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			runner: runner_id,
			new_name: name,
		} = self;

		make_request(
			&ctx.instance,
			ApiRequest::<UpdateRunnerRequest>::builder()
				.path(UpdateRunnerPath {
					workspace_id: ctx.workspace_id,
					runner_id,
				})
				.headers(UpdateRunnerRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateRunnerRequest { name: name.clone() })
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Renamed runner `{runner_id}` to `{name}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
