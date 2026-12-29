use std::path::PathBuf;

use models::api::workspace::secret::*;

use crate::{prelude::*, tui::Input};

/// Rename a secret, change its value, or both
///
/// Changing the value restarts the deployments that use the secret. On a
/// terminal, a secret that is given with nothing to change is asked what to
/// change.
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

/// Gets the name of a secret as it is now
async fn secret_name(ctx: &WorkspaceContext, secret_id: Uuid) -> Result<String, AppError> {
	Ok(make_request(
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
	.data
	.name)
}

impl Command for UpdateSecret {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactable() {
			return Ok(());
		}

		if inputs.secret.get().is_none() {
			crate::tui::search::<Secret>(
				ctx,
				&(),
				"The secret to update",
				&mut inputs.secret,
				false,
			)
			.await?;
		}

		let Some(secret_id) = inputs.secret.get().copied() else {
			return Ok(());
		};

		if inputs.name.is_given() || inputs.value.is_given() || inputs.value_file.is_given() {
			return Ok(());
		}

		let current = secret_name(ctx, secret_id).await?;
		let mut changed = false;

		let mut name = Input::new(Some(current.clone()));
		if !crate::tui::text("Name", &mut name)? {
			return Err(AppError::Aborted);
		}
		if let Some(name) = name.into_value() &&
			name != current
		{
			inputs.name.set(name);
			changed = true;
		}

		if ctx.ask("Change its value?", false)? {
			if !crate::tui::secret("Value", &mut inputs.value)? {
				return Err(AppError::Aborted);
			}

			changed |= inputs.value.get().is_some();
		}

		if !changed {
			return Err(AppError::InvalidInput("nothing was changed".to_string()));
		}

		Ok(())
	}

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
			None => secret_name(ctx, secret_id).await?,
		};

		make_request(
			&ctx.instance,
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
