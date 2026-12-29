use std::path::PathBuf;

use models::api::workspace::secret::*;

use crate::{prelude::*, tui::Input};

/// Create a new secret
///
/// On a terminal, a secret that is given without its name or its value is
/// asked for.
#[derive(Command)]
#[command(form = false)]
pub struct CreateSecret {
	/// The name of the secret
	#[tui(text, positional)]
	pub name: String,
	/// The value of the secret
	#[tui(secret)]
	pub value: Option<String>,
	/// A file to read the value of the secret from, in place of `--value`
	#[tui(file)]
	pub value_file: Option<PathBuf>,
}

impl Command for CreateSecret {
	type Context = WorkspaceContext;
	type Output = Output<CreateSecretResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if ctx.interactable() &&
			inputs.name.get().is_none() &&
			(!crate::tui::text("Name", &mut inputs.name)? || inputs.name.get().is_none())
		{
			return Err(AppError::Aborted);
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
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
			(Some(value), None) => value,
			(None, Some(path)) => std::fs::read_to_string(&path).map_err(|err| {
				AppError::InvalidInput(format!("couldn't read `{}`: {err}", path.display()))
					.for_flag("--value-file")
			})?,
			(None, None) => {
				let mut input = Input::new(None);

				if ctx.interactable() {
					crate::tui::secret("Value", &mut input)?;

					input.into_value().ok_or(AppError::Aborted)?
				} else {
					input.require("--value", "The value of the secret")?
				}
			}
		};

		let response = make_request(
			&ctx.instance,
			ApiRequest::<CreateSecretRequest>::builder()
				.path(CreateSecretPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateSecretRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateSecretRequest {
					name: name.clone(),
					value,
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!("Secret `{name}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
