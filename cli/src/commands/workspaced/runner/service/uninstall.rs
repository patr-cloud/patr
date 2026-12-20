use std::{path::Path, process};

use super::{run_systemctl, sudo_spawn_error};
use crate::prelude::*;

/// Stop, disable, and remove the installed runner service
#[derive(Command)]
#[command(form = false)]
pub struct UninstallRunnerService {
	/// Skip the confirmation prompt
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for UninstallRunnerService {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { yes } = self;

		if !Path::new("/run/systemd/system").exists() {
			return Err(AppError::RunnerError(
				"systemd is not available on this system".to_string(),
			));
		}

		let service_name = "patr-docker-runner.service".to_string();
		let service_file_path = format!("/etc/systemd/system/{service_name}");

		let is_root = uzers::get_current_uid() == 0;

		ctx.confirm(&format!("Stop, disable, and remove {service_name}?"), &yes)?;

		if !is_root {
			eprintln!(
				"This will use sudo to run systemctl and remove {service_file_path}. You may be prompted for your password."
			);
		}

		if let Err(err) = run_systemctl(&["stop", &service_name], is_root) {
			eprintln!("systemctl stop: {err} (continuing)");
		}
		if let Err(err) = run_systemctl(&["disable", &service_name], is_root) {
			eprintln!("systemctl disable: {err} (continuing)");
		}

		if is_root {
			match std::fs::remove_file(&service_file_path) {
				Ok(()) => {}
				Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
				Err(e) => {
					return Err(AppError::RunnerError(format!(
						"Failed to remove {service_file_path}: {e}"
					)));
				}
			}
		} else {
			let status = process::Command::new("sudo")
				.args(["rm", "-f", &service_file_path])
				.status()
				.map_err(|e| sudo_spawn_error(e, "sudo rm"))?;
			if !status.success() {
				return Err(AppError::RunnerError(format!(
					"Failed to remove {service_file_path} via sudo (exit status {status})"
				)));
			}
		}

		run_systemctl(&["daemon-reload"], is_root)?;

		Ok(Output {
			text: format!("Patr runner service `{service_name}` uninstalled."),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
