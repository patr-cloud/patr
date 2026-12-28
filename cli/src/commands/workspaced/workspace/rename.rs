use models::api::workspace::*;

use crate::prelude::*;

/// Rename a workspace
#[derive(Command)]
pub struct RenameWorkspace {
	/// The workspace to rename
	#[tui(search = Workspace, positional)]
	pub workspace: Uuid,
	/// New name of the workspace
	#[tui(text, positional)]
	pub new_name: String,
}

impl Command for RenameWorkspace {
	type Context = AuthContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			workspace: workspace_id,
			new_name,
		} = self;

		make_request(
			&ctx.instance,
			ApiRequest::<UpdateWorkspaceInfoRequest>::builder()
				.path(UpdateWorkspaceInfoPath { workspace_id })
				.headers(UpdateWorkspaceInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateWorkspaceInfoRequest {
					name: new_name.clone(),
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Renamed the workspace to `{new_name}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
