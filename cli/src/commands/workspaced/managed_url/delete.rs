use models::api::workspace::managed_url::*;

use super::{NamedManagedUrl, get_managed_url};
use crate::prelude::*;

/// Delete a managed URL
#[derive(Command)]
pub struct DeleteManagedUrl {
	/// The managed URL to delete, by its URL or ID
	#[tui(search = NamedManagedUrl, positional)]
	pub managed_url: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteManagedUrl {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			managed_url: managed_url_id,
			yes,
		} = self;

		let NamedManagedUrl { url, .. } = get_managed_url(ctx, managed_url_id).await?;

		ctx.confirm(
			&format!(
				"Are you sure you want to delete the managed URL `{url}` from the workspace `{}`?",
				ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteManagedURLRequest>::builder()
				.path(DeleteManagedURLPath {
					workspace_id: ctx.workspace_id,
					managed_url_id,
				})
				.headers(DeleteManagedURLRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted managed URL `{url}` successfully"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
