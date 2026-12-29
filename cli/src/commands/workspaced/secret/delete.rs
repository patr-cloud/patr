use models::api::workspace::secret::*;

use crate::prelude::*;

/// Delete a secret
#[derive(Command)]
pub struct DeleteSecret {
	/// The secret to delete
	#[tui(search = Secret, positional)]
	pub secret: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteSecret {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			secret: secret_id,
			yes,
		} = self;

		let secret = make_request(
			&ctx.instance,
			ApiRequest::<GetSecretInfoRequest>::builder()
				.path(GetSecretInfoPath {
					workspace_id: ctx.workspace_id,
					secret_id,
				})
				.headers(GetSecretInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.secret
		.data;

		ctx.confirm(
			&format!(
				"Are you sure you want to delete the secret `{}` from the workspace `{}`?",
				secret.name, ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteSecretRequest>::builder()
				.path(DeleteSecretPath {
					workspace_id: ctx.workspace_id,
					secret_id,
				})
				.headers(DeleteSecretRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted secret `{}` successfully", secret.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
