use comfy_table::Table;
use models::api::workspace::rbac::{
	ListAllPermissionsPath,
	ListAllPermissionsRequest,
	ListAllPermissionsRequestHeaders,
	ListAllPermissionsResponse,
};

use crate::prelude::*;

/// List all permissions a role can grant
#[derive(Command)]
pub struct ListPermissions {}

impl Command for ListPermissions {
	type Context = WorkspaceContext;
	type Output = Output<ListAllPermissionsResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListAllPermissionsRequest>::builder()
				.path(ListAllPermissionsPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListAllPermissionsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let formatted_rows = response
			.permissions
			.iter()
			.map(|permission| [permission.name.clone(), permission.description.clone()])
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["Name", "Description"])
				.add_rows(formatted_rows)
				.to_string(),
			json: response,
		})
	}
}
