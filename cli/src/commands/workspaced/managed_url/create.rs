use models::api::workspace::{domain::WorkspaceDomain, managed_url::*};

use super::{
	super::role_binding::resources_info,
	UrlType,
	UrlTypeArgs,
	UrlTypeInputs,
	UrlTypeVariant,
};
use crate::prelude::*;

/// Create a new managed URL
#[derive(Command)]
#[command(submit = "Create managed URL")]
pub struct CreateManagedUrl {
	/// The sub-domain of the URL, or `@` for the domain itself
	#[tui(text)]
	pub sub_domain: String,
	/// The domain of the URL
	#[tui(search = WorkspaceDomain)]
	pub domain: Uuid,
	/// The path of the URL
	#[tui(text, default = "/".to_string())]
	pub path: String,
	/// What the URL does
	#[tui(group)]
	pub r#type: UrlType,
}

impl Command for CreateManagedUrl {
	type Context = WorkspaceContext;
	type Output = Output<CreateManagedURLResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			sub_domain,
			domain: domain_id,
			path,
			r#type: url_type,
		} = self;

		let path = format!("/{}", path.trim_start_matches('/'));

		let response = make_request(
			ApiRequest::<CreateManagedURLRequest>::builder()
				.path(CreateManagedURLPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateManagedURLRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateManagedURLRequest {
					sub_domain,
					domain_id,
					path,
					url_type: url_type.into(),
				})
				.build(),
		)
		.await?
		.body;

		let url = resources_info(ctx, [response.id.id])
			.await?
			.remove(&response.id.id)
			.map(|info| info.name)
			.unwrap_or_else(|| response.id.id.to_string());

		Ok(Output {
			text: format!("Managed URL `{url}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
