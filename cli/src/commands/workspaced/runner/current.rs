use comfy_table::Table;
use common::prelude::RunnerSettings;
use docker::prelude::DockerSettings;
use models::api::workspace::runner::*;

use crate::prelude::*;

/// Print info about the runner configured on this host
///
/// Auto-detects whether one is set up by looking for its config file — no
/// positional argument needed.
#[derive(Command)]
#[command(form = false)]
pub struct CurrentRunner {}

impl Command for CurrentRunner {
	type Context = LocalContext;
	type Output = Output<GetRunnerInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		if !crate::utils::runner_config_path().exists() {
			return Err(AppError::RunnerError(
				"No runner is configured on this host. Run `patr runner setup` to configure one."
					.to_string(),
			));
		}

		let config_path = crate::utils::runner_config_path();

		let config_str = std::fs::read_to_string(&config_path).map_err(|e| {
			AppError::RunnerError(format!(
				"Failed to read config file at {}: {e}",
				config_path.display()
			))
		})?;

		let config = serde_json::from_str::<RunnerSettings<DockerSettings>>(&config_str)
			.map_err(|e| AppError::RunnerError(format!("Failed to parse config: {e}")))?;

		let runner_type_str = "docker";

		let RunnerSettings {
			instance,
			workspace_id,
			runner_id,
			api_token,
			..
		} = config;

		super::check_runner_instance(ctx, &instance)?;

		let runner = make_request(
			&ctx.instance,
			ApiRequest::<GetRunnerInfoRequest>::builder()
				.path(GetRunnerInfoPath {
					workspace_id,
					runner_id,
				})
				.headers(GetRunnerInfoRequestHeaders {
					authorization: api_token,
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.runner;

		let connected = if runner.data.connected {
			"✅ Connected"
		} else {
			"❌ Disconnected"
		};

		let mut table = Table::new();
		table.add_row(["Config".to_string(), config_path.display().to_string()]);
		table.add_row(["Type".to_string(), runner_type_str.to_string()]);
		if !ctx.instance.is_cloud() {
			table.add_row(["Server".to_string(), ctx.instance.to_string()]);
		}
		table.add_row(["Workspace ID".to_string(), workspace_id.to_string()]);
		table.add_row(["Runner ID".to_string(), runner_id.to_string()]);
		table.add_row(["Runner Name".to_string(), runner.data.name.clone()]);
		table.add_row(["Status".to_string(), connected.to_string()]);

		Ok(Output {
			text: table.to_string(),
			json: GetRunnerInfoResponse { runner },
		})
	}
}
