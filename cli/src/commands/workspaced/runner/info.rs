use comfy_table::Table;
use models::api::workspace::runner::*;

use crate::prelude::*;

/// Print info about a runner in the workspace
#[derive(Command)]
pub struct RunnerInfo {
	/// The runner to print info about
	#[tui(search = Runner, positional)]
	pub runner: Uuid,
}

impl Command for RunnerInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetRunnerInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { runner: runner_id } = self;

		let runner = make_request(
			&ctx.instance,
			ApiRequest::<GetRunnerInfoRequest>::builder()
				.path(GetRunnerInfoPath {
					workspace_id: ctx.workspace_id,
					runner_id,
				})
				.headers(GetRunnerInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.runner;

		let api_version = super::api_version(&ctx.instance).await?;

		let connected = if runner.data.connected {
			"✅ Connected"
		} else {
			"❌ Disconnected"
		};

		let mut table = Table::new();
		table.add_row(["Runner ID".to_string(), runner.id.to_string()]);
		table.add_row(["Runner Name".to_string(), runner.data.name.clone()]);
		table.add_row(["Status".to_string(), connected.to_string()]);
		table.add_row([
			"Last Seen".to_string(),
			runner
				.data
				.last_seen
				.map(|last_seen| last_seen.to_string())
				.unwrap_or_else(|| "-".to_string()),
		]);
		table.add_row([
			"Version".to_string(),
			super::version_text(&runner.data, &api_version),
		]);

		let mut text = table.to_string();
		if super::is_outdated(&runner.data, &api_version) {
			text.push_str(
				"\nRun `patr upgrade` and then `sudo systemctl restart patr-docker-runner` on the \
				 runner's host to update it.",
			);
		}

		Ok(Output {
			text,
			json: GetRunnerInfoResponse { runner },
		})
	}
}
