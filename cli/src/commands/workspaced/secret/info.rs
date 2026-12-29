use comfy_table::Table;
use models::api::workspace::secret::*;

use crate::prelude::*;

/// Print info about a secret
///
/// The value of a secret is never shown.
#[derive(Command)]
pub struct SecretInfo {
	/// The secret to print info about
	#[tui(search = Secret, positional)]
	pub secret: Uuid,
}

impl Command for SecretInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetSecretInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { secret: secret_id } = self;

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
		.secret;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), secret.id.to_string()]);
		table.add_row(["Name".to_string(), secret.data.name.clone()]);
		table.add_row(["Created".to_string(), secret.data.created.to_string()]);
		table.add_row([
			"Last Updated".to_string(),
			secret.data.last_updated.to_string(),
		]);

		Ok(Output {
			text: table.to_string(),
			json: GetSecretInfoResponse { secret },
		})
	}
}
