use comfy_table::Table;
use models::api::workspace::*;

use crate::prelude::*;

/// Print info about the workspace
#[derive(Command)]
pub struct WorkspaceInfo {}

impl Command for WorkspaceInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetWorkspaceInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<GetWorkspaceInfoRequest>::builder()
				.path(GetWorkspaceInfoPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(GetWorkspaceInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), response.workspace.id.to_string()]);
		table.add_row(["Name".to_string(), response.workspace.name.clone()]);
		table.add_row([
			"Super Admin ID".to_string(),
			response.workspace.super_admin_id.to_string(),
		]);

		Ok(Output {
			text: table.to_string(),
			json: response,
		})
	}
}
