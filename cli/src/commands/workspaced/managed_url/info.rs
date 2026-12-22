use comfy_table::Table;
use models::api::workspace::managed_url::*;

use super::{super::role_binding::resources_info, NamedManagedUrl, get_managed_url, type_text};
use crate::prelude::*;

/// Print info about a managed URL
#[derive(Command)]
pub struct ManagedUrlInfo {
	/// The managed URL to print info about, by its URL or ID
	#[tui(search = NamedManagedUrl, positional)]
	pub managed_url: Uuid,
}

impl Command for ManagedUrlInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetManagedURLInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			managed_url: managed_url_id,
		} = self;

		let NamedManagedUrl { url, managed_url } = get_managed_url(ctx, managed_url_id).await?;

		let deployments = resources_info(
			ctx,
			match managed_url.url_type {
				ManagedUrlType::ProxyDeployment { deployment_id, .. } => Some(deployment_id),
				_ => None,
			},
		)
		.await?;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), managed_url_id.to_string()]);
		table.add_row(["URL".to_string(), url]);
		table.add_row([
			"Does".to_string(),
			type_text(&managed_url.url_type, &deployments),
		]);
		table.add_row([
			"Active".to_string(),
			match managed_url.is_active {
				true => "✅ Active",
				false => "❌ Inactive",
			}
			.to_string(),
		]);

		Ok(Output {
			text: table.to_string(),
			json: GetManagedURLInfoResponse {
				managed_url: WithId {
					id: managed_url_id,
					data: managed_url,
				},
			},
		})
	}
}
