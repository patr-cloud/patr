use models::api::workspace::*;

use crate::prelude::*;

/// Delete a workspace
#[derive(Command)]
pub struct DeleteWorkspace {
	/// The workspace to delete
	#[tui(search = Workspace, positional)]
	pub workspace: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteWorkspace {
	type Context = AuthContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			workspace: workspace_id,
			yes,
		} = self;

		let workspace = make_request(
			&ctx.instance,
			ApiRequest::<GetWorkspaceInfoRequest>::builder()
				.path(GetWorkspaceInfoPath { workspace_id })
				.headers(GetWorkspaceInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspace
		.data;

		ctx.confirm(
			&format!(
				"Are you sure you want to delete the workspace `{}`?",
				workspace.name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteWorkspaceRequest>::builder()
				.path(DeleteWorkspacePath { workspace_id })
				.headers(DeleteWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		let mut state = ctx.state.clone();
		if ctx.is_logged_in() &&
			let AuthState::LoggedIn {
				current_workspace, ..
			} = &mut state.auth &&
			*current_workspace == Some(workspace_id)
		{
			*current_workspace = None;
			state.save()?;
		}

		Ok(Output {
			text: format!("Deleted workspace `{}` successfully", workspace.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
