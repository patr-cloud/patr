use comfy_table::Table;
use models::api::user::*;

use crate::prelude::*;

/// List all workspaces that the user is a part of
#[derive(Command)]
pub struct ListWorkspaces {}

impl Command for ListWorkspaces {
	type Context = AuthContext;
	type Output = Output<ListUserWorkspacesResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let workspaces = make_request(
			&ctx.instance,
			ApiRequest::<ListUserWorkspacesRequest>::builder()
				.headers(ListUserWorkspacesRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspaces;

		let mut formatted_workspaces = Vec::with_capacity(workspaces.len());

		for workspace in &workspaces {
			let super_admin = make_request(
				&ctx.instance,
				ApiRequest::<GetUserDetailsRequest>::builder()
					.path(GetUserDetailsPath {
						user_id: workspace.super_admin_id,
					})
					.headers(GetUserDetailsRequestHeaders {
						authorization: ctx.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await?
			.body
			.basic_user_info;

			formatted_workspaces.push([
				workspace.id.to_string(),
				workspace.name.to_owned(),
				format!("{} {}", super_admin.first_name, super_admin.last_name),
			]);
		}

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Super Admin"])
				.add_rows(formatted_workspaces)
				.to_string(),
			json: ListUserWorkspacesResponse { workspaces },
		})
	}
}
