use std::{
	path::Path,
	process::{self, Stdio},
};

use serde::Serialize;

use crate::prelude::*;

/// Show `systemctl status` for the installed runner service
#[derive(Command)]
#[command(form = false)]
pub struct RunnerServiceStatus {}

/// JSON output shape for `patr runner service status`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunnerServiceStatusOutput {
	/// Systemd unit name that was queried.
	pub service: String,
	/// Exit code from `systemctl status` (None if the process was terminated
	/// by a signal).
	pub exit_status: Option<i32>,
}

impl Command for RunnerServiceStatus {
	type Context = LocalContext;
	type Output = Output<RunnerServiceStatusOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		if !Path::new("/run/systemd/system").exists() {
			return Err(AppError::RunnerError(
				"systemd is not available on this system".to_string(),
			));
		}

		let service_name = "patr-docker-runner.service".to_string();

		// JSON modes would interleave systemctl's human-text output with the JSON
		// payload on stdout and break machine parsing. Consumers get the exit code
		// in the JSON body; re-run in text mode to see the diagnostic text.
		let (stdout, stderr) = match ctx.output {
			OutputType::Text => (Stdio::inherit(), Stdio::inherit()),
			OutputType::Json | OutputType::PrettyJson => (Stdio::null(), Stdio::null()),
		};

		let status = process::Command::new("systemctl")
			.args(["status", &service_name])
			.stdout(stdout)
			.stderr(stderr)
			.status()
			.map_err(|e| AppError::RunnerError(format!("Failed to run systemctl: {e}")))?;

		Ok(Output {
			text: String::new(),
			json: RunnerServiceStatusOutput {
				service: service_name,
				exit_status: status.code(),
			},
		})
	}
}
