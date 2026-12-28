use models::api::workspace::*;

use crate::prelude::*;

/// Switch to another workspace
#[derive(Command)]
pub struct SwitchWorkspace {
	/// The workspace to switch to
	#[tui(search = Workspace, positional)]
	pub workspace: Uuid,
}

impl Command for SwitchWorkspace {
	type Context = AuthContext;
	type Output = Output<GetWorkspaceInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			workspace: workspace_id,
		} = self;

		let mut state = ctx.state.clone();
		let current_workspace = match &mut state.auth {
			AuthState::LoggedIn {
				current_workspace, ..
			} if ctx.is_logged_in() => current_workspace,
			_ => return Err(ctx.not_logged_in()),
		};

		let response = make_request(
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
		.body;

		*current_workspace = Some(workspace_id);
		state.save()?;

		Ok(Output {
			text: format!("Switched to workspace `{}`", response.workspace.name),
			json: response,
		})
	}
}
