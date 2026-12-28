use comfy_table::Table;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Print how much the container registry of the workspace holds
#[derive(Command)]
pub struct RegistryUsage {}

impl Command for RegistryUsage {
	type Context = WorkspaceContext;
	type Output = Output<GetContainerRegistryUsageResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<GetContainerRegistryUsageRequest>::builder()
				.path(GetContainerRegistryUsagePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(GetContainerRegistryUsageRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let mut table = Table::new();
		table.add_row(["Storage Used".to_string(), format_size(response.used_bytes)]);
		table.add_row([
			"Repositories".to_string(),
			response.repository_count.to_string(),
		]);
		table.add_row(["Images".to_string(), response.image_count.to_string()]);

		Ok(Output {
			text: table.to_string(),
			json: response,
		})
	}
}
