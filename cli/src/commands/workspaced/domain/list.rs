use comfy_table::Table;
use models::api::workspace::domain::*;

use crate::prelude::*;

/// List all domains in the workspace
#[derive(Command)]
pub struct ListDomains {}

impl Command for ListDomains {
	type Context = WorkspaceContext;
	type Output = Output<ListDomainsInWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut domains = vec![];
		let mut start = 0;

		loop {
			let response = make_request(
				ApiRequest::<ListDomainsInWorkspaceRequest>::builder()
					.path(ListDomainsInWorkspacePath {
						workspace_id: ctx.workspace_id,
					})
					.headers(ListDomainsInWorkspaceRequestHeaders {
						authorization: ctx.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.query(ListResourceQuery {
						page: start / ListResourceQuery::DEFAULT_PAGE_SIZE,
						count: ListResourceQuery::DEFAULT_PAGE_SIZE,
						search: Default::default(),
						sort: Default::default(),
						additional_query: (),
					})
					.build(),
			)
			.await?;

			start += response.body.domains.len();
			domains.extend(response.body.domains);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = domains
			.iter()
			.map(|domain| {
				[
					domain.id.to_string(),
					domain.name.clone(),
					match domain.is_verified {
						true => "✅ Verified",
						false => "❌ Unverified",
					}
					.to_owned(),
					domain
						.last_verified
						.map(|last_verified| last_verified.to_string())
						.unwrap_or_else(|| "-".to_string()),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Verified", "Last Verified"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListDomainsInWorkspaceResponse { domains },
		})
	}
}
