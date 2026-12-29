use models::api::workspace::service_account::*;

use crate::prelude::*;

/// Replace the token of a service account
///
/// The old token stops working at once, and the new one is shown once.
#[derive(Command)]
pub struct RegenerateServiceAccountToken {
	/// The service account to replace the token of
	#[tui(search = ServiceAccount, positional)]
	pub account: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for RegenerateServiceAccountToken {
	type Context = WorkspaceContext;
	type Output = Output<RegenerateServiceAccountTokenResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			account: service_account_id,
			yes,
		} = self;

		let service_account = super::get_service_account(ctx, service_account_id)
			.await?
			.service_account
			.data;

		ctx.confirm(
			&format!(
				"Are you sure you want to replace the token of the service account `{}` in the \
				 workspace `{}`? The old token stops working at once.",
				service_account.name, ctx.workspace_name
			),
			&yes,
		)?;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<RegenerateServiceAccountTokenRequest>::builder()
				.path(RegenerateServiceAccountTokenPath {
					workspace_id: ctx.workspace_id,
					service_account_id,
				})
				.headers(RegenerateServiceAccountTokenRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!(
				concat!(
					"Replaced the token of service account `{}`\n",
					"Token: {}\n",
					"The token won't be shown again, so save it now.",
				),
				service_account.name, response.token
			),
			json: response,
		})
	}
}
