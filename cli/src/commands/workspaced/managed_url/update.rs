use models::api::workspace::managed_url::*;

use super::{
	NamedManagedUrl,
	UrlType,
	UrlTypeArgs,
	UrlTypeInputs,
	UrlTypeVariant,
	ask_url_type,
	get_managed_url,
	type_text,
};
use crate::{prelude::*, tui::Input};

/// Change the path of a managed URL, what it does, or both
///
/// What it does is replaced as a whole: with `--type`, every input of that
/// type has to be given again. Its sub-domain and domain can't be changed. On
/// a terminal, one that is given with nothing to change is asked what to
/// change.
#[derive(Command)]
#[command(form = false)]
pub struct UpdateManagedUrl {
	/// The managed URL to update, by its URL or ID
	#[tui(search = NamedManagedUrl, positional)]
	pub managed_url: Uuid,
	/// The new path of the URL
	#[tui(text)]
	pub path: Option<String>,
	/// What the URL does from now on
	#[tui(group)]
	pub r#type: Option<UrlType>,
}

impl Command for UpdateManagedUrl {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactable() {
			return Ok(());
		}

		if inputs.managed_url.get().is_none() {
			crate::tui::search::<NamedManagedUrl>(
				ctx,
				&(),
				"The managed URL to update",
				&mut inputs.managed_url,
				false,
			)
			.await?;
		}

		let Some(managed_url_id) = inputs.managed_url.get().copied() else {
			return Ok(());
		};

		if inputs.r#type.variant.get().is_some() {
			return ask_url_type(ctx, &mut inputs.r#type).await;
		}

		if inputs.path.is_given() {
			return Ok(());
		}

		let NamedManagedUrl { managed_url, .. } = get_managed_url(ctx, managed_url_id).await?;
		let mut changed = false;

		let mut path = Input::new(Some(managed_url.path.clone()));
		if !crate::tui::text("Path", &mut path)? {
			return Err(AppError::Aborted);
		}
		if let Some(path) = path.into_value() &&
			path != managed_url.path
		{
			inputs.path.set(path);
			changed = true;
		}

		let deployments = match &managed_url.url_type {
			ManagedUrlType::ProxyDeployment { deployment_id, .. } => {
				resources_info(ctx, [*deployment_id]).await?
			}
			_ => Default::default(),
		};

		if ctx.ask(
			&format!(
				"It does this now: {}. Change that?",
				type_text(&managed_url.url_type, &deployments)
			),
			false,
		)? {
			ask_url_type(ctx, &mut inputs.r#type).await?;
			changed = true;
		}

		if !changed {
			return Err(AppError::InvalidInput("nothing was changed".to_string()));
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			managed_url: managed_url_id,
			path,
			r#type: url_type,
		} = self;

		if path.is_none() && url_type.is_none() {
			return Err(AppError::InvalidInput(
				"nothing to update: pass --path or --type".to_string(),
			));
		}

		let NamedManagedUrl { url, managed_url } = get_managed_url(ctx, managed_url_id).await?;

		make_request(
			&ctx.instance,
			ApiRequest::<UpdateManagedURLRequest>::builder()
				.path(UpdateManagedURLPath {
					workspace_id: ctx.workspace_id,
					managed_url_id,
				})
				.headers(UpdateManagedURLRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateManagedURLRequest {
					path: path.unwrap_or(managed_url.path),
					url_type: url_type.map_or(managed_url.url_type, Into::into),
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Updated managed URL `{url}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
