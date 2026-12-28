use models::api::workspace::service_account::*;

use crate::prelude::*;

/// Delete a service account
///
/// Its token stops working.
#[derive(Command)]
pub struct DeleteServiceAccount {
	/// The service account to delete
	#[tui(search = ServiceAccount, positional)]
	pub account: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteServiceAccount {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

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
				"Are you sure you want to delete the service account `{}` from the workspace \
				 `{}`?",
				service_account.name, ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteServiceAccountRequest>::builder()
				.path(DeleteServiceAccountPath {
					workspace_id: ctx.workspace_id,
					service_account_id,
				})
				.headers(DeleteServiceAccountRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!(
				"Deleted service account `{}` successfully",
				service_account.name
			),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
