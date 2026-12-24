use comfy_table::Table;
use models::api::workspace::rbac::role::*;

use crate::prelude::*;

/// List all roles in the workspace
#[derive(Command)]
pub struct ListRoles {}

impl Command for ListRoles {
	type Context = WorkspaceContext;
	type Output = Output<ListAllRolesResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut roles = vec![];
		let mut start = 0;

		loop {
			let response = make_request(
				ApiRequest::<ListAllRolesRequest>::builder()
					.path(ListAllRolesPath {
						workspace_id: ctx.workspace_id,
					})
					.headers(ListAllRolesRequestHeaders {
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

			start += response.body.roles.len();
			roles.extend(response.body.roles);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = roles
			.iter()
			.map(|role| {
				[
					role.id.to_string(),
					role.name.clone(),
					role.description.clone(),
					match role.is_immutable {
						true => "Built-in",
						false => "Custom",
					}
					.to_owned(),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Description", "Type"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListAllRolesResponse { roles },
		})
	}
}
