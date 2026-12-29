use models::api::workspace::domain::*;

use super::verification_steps;
use crate::prelude::*;

/// Add a domain to the workspace
#[derive(Command)]
pub struct AddDomain {
	/// The name of the domain
	#[tui(text, positional)]
	pub name: String,
}

impl Command for AddDomain {
	type Context = WorkspaceContext;
	type Output = Output<AddDomainToWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { name } = self;

		let name = name.to_lowercase();

		let response = make_request(
			&ctx.instance,
			ApiRequest::<AddDomainToWorkspaceRequest>::builder()
				.path(AddDomainToWorkspacePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(AddDomainToWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(AddDomainToWorkspaceRequest {
					domain: name.clone(),
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!(
				"Domain `{name}` added with ID `{}`\n\n{}",
				response.id.id,
				verification_steps(response.id.id, &name)
			),
			json: response,
		})
	}
}
