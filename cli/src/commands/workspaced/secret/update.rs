use std::path::PathBuf;

use models::api::workspace::secret::*;

use crate::prelude::*;

/// Rename a secret, change its value, or both
///
/// Changing the value restarts the deployments that use the secret.
#[derive(Command)]
#[command(form = false)]
pub struct UpdateSecret {
	/// The secret to update
	#[tui(search = Secret, positional)]
	pub secret: Uuid,
	/// The new name of the secret
	#[tui(text, short = 'n')]
	pub name: Option<String>,
	/// The new value of the secret
	#[tui(secret)]
	pub value: Option<String>,
	/// A file to read the new value of the secret from, in place of `--value`
	#[tui(file)]
	pub value_file: Option<PathBuf>,
}

impl Command for UpdateSecret {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			secret: secret_id,
			name,
			value,
			value_file,
		} = self;

		let value = match (value, value_file) {
			(Some(_), Some(_)) => {
				return Err(AppError::InvalidInput(
					"--value and --value-file can't be given together".to_string(),
				));
			}
			(Some(value), None) => Some(value),
			(None, Some(path)) => Some(std::fs::read_to_string(&path).map_err(|err| {
				AppError::InvalidInput(format!("couldn't read `{}`: {err}", path.display()))
					.for_flag("--value-file")
			})?),
			(None, None) => None,
		};

		if name.is_none() && value.is_none() {
			return Err(AppError::InvalidInput(
				"nothing to update: pass --name, --value or --value-file".to_string(),
			));
		}

		let renamed = name.is_some();
		let rotated = value.is_some();

		let name = match name {
			Some(name) => name,
			None => {
				make_request(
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
				.data
				.name
			}
		};

		make_request(
			ApiRequest::<UpdateSecretRequest>::builder()
				.path(UpdateSecretPath {
					workspace_id: ctx.workspace_id,
					secret_id,
				})
				.headers(UpdateSecretRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateSecretRequest {
					name: name.clone(),
					value,
				})
				.build(),
		)
		.await?;

		let text = match (renamed, rotated) {
			(true, true) => format!(
				"Renamed the secret to `{name}` and changed its value. The deployments using it \
				 will restart."
			),
			(true, false) => format!("Renamed the secret to `{name}`"),
			_ => format!(
				"Changed the value of secret `{name}`. The deployments using it will restart."
			),
		};

		Ok(Output {
			text,
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
