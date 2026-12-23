use models::api::workspace::service_account::*;

use crate::prelude::*;

/// Rename a service account, change its description, or both
///
/// Its token and the roles it holds stay as they are.
#[derive(Command)]
#[command(form = false)]
pub struct UpdateServiceAccount {
	/// The service account to update
	#[tui(search = ServiceAccount, positional)]
	pub account: Uuid,
	/// The new name of the service account
	#[tui(text, short = 'n')]
	pub name: Option<String>,
	/// The new description of the service account
	#[tui(text)]
	pub description: Patch<String>,
}

impl Command for UpdateServiceAccount {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			account: service_account_id,
			name,
			description,
		} = self;

		if name.is_none() && description.is_keep() {
			return Err(AppError::InvalidInput(
				"nothing to update: pass --name, --description or --clear-description".to_string(),
			));
		}

		let GetServiceAccountInfoResponse {
			service_account,
			role_bindings,
		} = super::get_service_account(ctx, service_account_id).await?;

		let name = name.unwrap_or(service_account.data.name);

		make_request(
			ApiRequest::<UpdateServiceAccountRequest>::builder()
				.path(UpdateServiceAccountPath {
					workspace_id: ctx.workspace_id,
					service_account_id,
				})
				.headers(UpdateServiceAccountRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateServiceAccountRequest {
					service_account: ServiceAccount {
						name: name.clone(),
						description: description.merge(service_account.data.description),
					},
					role_bindings,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Updated service account `{name}` successfully"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
