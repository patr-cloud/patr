use comfy_table::Table;
use models::api::workspace::secret::*;

use crate::prelude::*;

/// List all secrets in the workspace
#[derive(Command)]
pub struct ListSecrets {}

impl Command for ListSecrets {
	type Context = WorkspaceContext;
	type Output = Output<ListSecretsForWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut secrets = vec![];
		let mut start = 0;

		loop {
			let response = make_request(
				ApiRequest::<ListSecretsForWorkspaceRequest>::builder()
					.path(ListSecretsForWorkspacePath {
						workspace_id: ctx.workspace_id,
					})
					.headers(ListSecretsForWorkspaceRequestHeaders {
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

			start += response.body.secrets.len();
			secrets.extend(response.body.secrets);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = secrets
			.iter()
			.map(|secret| {
				[
					secret.id.to_string(),
					secret.name.clone(),
					secret.created.to_string(),
					secret.last_updated.to_string(),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Created", "Last Updated"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListSecretsForWorkspaceResponse { secrets },
		})
	}
}
