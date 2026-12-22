use models::api::workspace::managed_url::*;

use super::{
	NamedManagedUrl,
	UrlType,
	UrlTypeArgs,
	UrlTypeInputs,
	UrlTypeVariant,
	get_managed_url,
};
use crate::prelude::*;

/// Change the path of a managed URL, what it does, or both
///
/// What it does is replaced as a whole: with `--type`, every input of that
/// type has to be given again. Its sub-domain and domain can't be changed.
#[derive(Command)]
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
