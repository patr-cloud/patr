use models::api::workspace::service_account::*;

use crate::prelude::*;

/// Create a new service account
///
/// It is created without any roles, and its token is shown once.
#[derive(Command)]
pub struct CreateServiceAccount {
	/// The name of the service account
	#[tui(text, positional)]
	pub name: String,
	/// What the service account is used for
	#[tui(text)]
	pub description: Option<String>,
}

impl Command for CreateServiceAccount {
	type Context = WorkspaceContext;
	type Output = Output<CreateServiceAccountResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { name, description } = self;

		let response = make_request(
			ApiRequest::<CreateServiceAccountRequest>::builder()
				.path(CreateServiceAccountPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateServiceAccountRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateServiceAccountRequest {
					service_account: ServiceAccount {
						name: name.clone(),
						description,
					},
					role_bindings: vec![],
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!(
				concat!(
					"Service account `{}` created with ID `{}`\n",
					"Token: {}\n",
					"The token won't be shown again, so save it now.\n",
					"The service account holds no roles yet. Grant it one with `patr \
					 service-account grant {} --role <ROLE> --on <RESOURCE>`.",
				),
				name, response.id.id, response.token, name
			),
			json: response,
		})
	}
}
