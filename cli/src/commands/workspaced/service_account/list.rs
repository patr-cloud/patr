use comfy_table::Table;
use models::api::workspace::service_account::*;

use crate::prelude::*;

/// List all service accounts in the workspace
#[derive(Command)]
pub struct ListServiceAccounts {}

impl Command for ListServiceAccounts {
	type Context = WorkspaceContext;
	type Output = Output<ListServiceAccountsResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut service_accounts = vec![];
		let mut start = 0;

		loop {
			let response = make_request(
				ApiRequest::<ListServiceAccountsRequest>::builder()
					.path(ListServiceAccountsPath {
						workspace_id: ctx.workspace_id,
					})
					.headers(ListServiceAccountsRequestHeaders {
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

			start += response.body.service_accounts.len();
			service_accounts.extend(response.body.service_accounts);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = service_accounts
			.iter()
			.map(|service_account| {
				[
					service_account.id.to_string(),
					service_account.name.clone(),
					service_account
						.description
						.clone()
						.unwrap_or_else(|| "-".to_string()),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Description"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListServiceAccountsResponse { service_accounts },
		})
	}
}
