use comfy_table::Table;
use models::api::workspace::runner::*;

use crate::prelude::*;

/// List all runners in the workspace
#[derive(Command)]
pub struct ListRunners {}

impl Command for ListRunners {
	type Context = WorkspaceContext;
	type Output = Output<ListRunnersForWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let runners = every_page(async |page| {
			let response = make_request(
				&ctx.instance,
				ApiRequest::<ListRunnersForWorkspaceRequest>::builder()
					.path(ListRunnersForWorkspacePath {
						workspace_id: ctx.workspace_id,
					})
					.headers(ListRunnersForWorkspaceRequestHeaders {
						authorization: ctx.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.query(ListResourceQuery {
						page,
						count: ListResourceQuery::DEFAULT_PAGE_SIZE,
						search: Default::default(),
						sort: Default::default(),
						additional_query: (),
					})
					.build(),
			)
			.await?;

			Ok((response.body.runners, response.headers.total_count.0))
		})
		.await?;

		let api_version = super::api_version(&ctx.instance).await?;

		let mut formatted_runners = Vec::with_capacity(runners.len());

		for runner in &runners {
			let connected = make_request(
				&ctx.instance,
				ApiRequest::<GetRunnerInfoRequest>::builder()
					.path(GetRunnerInfoPath {
						workspace_id: ctx.workspace_id,
						runner_id: runner.id,
					})
					.headers(GetRunnerInfoRequestHeaders {
						authorization: ctx.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await?
			.body
			.runner
			.data
			.connected;
			formatted_runners.push([
				runner.id.to_string(),
				runner.name.clone(),
				match connected {
					true => "✅ Connected",
					false => "❌ Disconnected",
				}
				.to_owned(),
				super::version_text(runner, &api_version),
			])
		}

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Connected", "Version"])
				.add_rows(formatted_runners)
				.to_string(),
			json: ListRunnersForWorkspaceResponse { runners },
		})
	}
}
