use comfy_table::Table;
use models::api::workspace::managed_url::*;

use super::{super::role_binding::resources_info, NamedManagedUrl, list_managed_urls, type_text};
use crate::prelude::*;

/// List all managed URLs in the workspace
#[derive(Command)]
pub struct ListManagedUrls {}

impl Command for ListManagedUrls {
	type Context = WorkspaceContext;
	type Output = Output<ListManagedURLResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let urls = list_managed_urls(ctx, Default::default()).await?;

		let deployments = resources_info(
			ctx,
			urls.iter()
				.filter_map(|(_, url)| match url.managed_url.url_type {
					ManagedUrlType::ProxyDeployment { deployment_id, .. } => Some(deployment_id),
					_ => None,
				}),
		)
		.await?;

		let formatted_rows = urls
			.iter()
			.map(|(id, NamedManagedUrl { url, managed_url })| {
				[
					id.to_string(),
					url.clone(),
					type_text(&managed_url.url_type, &deployments),
					match managed_url.is_active {
						true => "✅ Active",
						false => "❌ Inactive",
					}
					.to_owned(),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "URL", "Does", "Active"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListManagedURLResponse {
				urls: urls
					.into_iter()
					.map(|(id, NamedManagedUrl { managed_url, .. })| WithId {
						id,
						data: managed_url,
					})
					.collect(),
			},
		})
	}
}
