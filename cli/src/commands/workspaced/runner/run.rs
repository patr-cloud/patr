use std::path::PathBuf;

use common::prelude::{Runner, RunnerSettings};
use docker::prelude::{DockerRunner, DockerSettings};

use crate::prelude::*;

/// Run the configured runner in the foreground
#[derive(Command)]
#[command(form = false)]
pub struct RunRunner {
	/// Path to the config file (defaults to the standard location)
	#[tui(file, short = 'c')]
	pub config: Option<PathBuf>,
}

impl Command for RunRunner {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, _ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { config } = self;

		let config_path = config.unwrap_or_else(crate::utils::runner_config_path);

		let config_str = std::fs::read_to_string(&config_path).map_err(|e| {
			AppError::RunnerError(format!(
				"Failed to read config file at {}: {e}",
				config_path.display()
			))
		})?;

		let config = serde_json::from_str::<RunnerSettings<DockerSettings>>(&config_str)
			.map_err(|e| AppError::RunnerError(format!("Failed to parse config: {e}")))?;

		let runner = Runner::<DockerRunner>::init_with_config(config)
			.await
			.map_err(|e| AppError::RunnerError(e.to_string()))?;

		runner
			.run()
			.await
			.map_err(|e| AppError::RunnerError(e.to_string()))?
	}
}
