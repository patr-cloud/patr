use models::api::workspace::*;

use crate::prelude::*;

/// Create a new workspace
#[derive(Command)]
pub struct CreateWorkspace {
	/// The name of the workspace
	#[tui(text, positional)]
	pub name: String,
}

impl Command for CreateWorkspace {
	type Context = AuthContext;
	type Output = Output<CreateWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { name } = self;

		let response = make_request(
			ApiRequest::<CreateWorkspaceRequest>::builder()
				.body(CreateWorkspaceRequest { name: name.clone() })
				.headers(CreateWorkspaceRequestHeaders {
					user_agent: constants::USER_AGENT,
					authorization: ctx.actor.token().clone(),
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!("Workspace `{name}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
