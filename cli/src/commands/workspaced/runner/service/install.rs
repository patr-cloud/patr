use std::{
	io::Write,
	path::{Path, PathBuf},
	process::{self, Stdio},
};

use common::prelude::RunnerSettings;
use docker::prelude::DockerSettings;

use super::{run_systemctl, sudo_spawn_error};
use crate::prelude::*;

/// Install the runner as a systemd service
///
/// Run this command without sudo. Patr resolves your config and renders the
/// systemd unit as your user, then uses `sudo` to write the unit file and run
/// `systemctl`. You may be prompted for your password.
#[derive(Command)]
#[command(form = false)]
pub struct InstallRunnerService {
	/// Path to the config file (defaults to the standard location)
	#[tui(file, short = 'c')]
	pub config: Option<PathBuf>,
	/// Enable and start the service once it is installed
	#[tui(flag)]
	pub start: Option<bool>,
}

impl Command for InstallRunnerService {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { config, start } = self;

		if !Path::new("/run/systemd/system").exists() {
			return Err(AppError::RunnerError(
				"systemd is not available on this system".to_string(),
			));
		}

		let config_path = config.unwrap_or_else(crate::utils::runner_config_path);

		if !config_path.exists() {
			return Err(AppError::RunnerError(format!(
				"Config file not found at {}. Run `patr runner setup` first.",
				config_path.display()
			)));
		}

		let config_path = config_path.canonicalize().map_err(|e| {
			AppError::RunnerError(format!(
				"Failed to resolve config path {}: {e}",
				config_path.display()
			))
		})?;

		let config = serde_json::from_str::<RunnerSettings<DockerSettings>>(
			&std::fs::read_to_string(&config_path).map_err(|e| {
				AppError::RunnerError(format!(
					"Failed to read config file at {}: {e}",
					config_path.display()
				))
			})?,
		)
		.map_err(|e| AppError::RunnerError(format!("Failed to parse config: {e}")))?;

		let database_dir = Path::new(&config.database.file)
			.parent()
			.and_then(|dir| dir.canonicalize().ok())
			.ok_or_else(|| {
				AppError::RunnerError(format!(
					"Failed to resolve the directory of the runner database {}",
					config.database.file
				))
			})?;

		let patr_binary = std::env::current_exe()
			.and_then(|p| p.canonicalize())
			.map_err(|e| {
				AppError::RunnerError(format!("Failed to determine patr binary path: {e}"))
			})?;

		let uid = uzers::get_current_uid();
		// Running under `sudo patr runner service install` would otherwise silently
		// install a unit that runs as root. The command is designed to be invoked
		// without sudo — it escalates only for the write + systemctl calls.
		if uid == 0 && std::env::var_os("SUDO_UID").is_some() {
			return Err(AppError::RunnerError(
				"Don't invoke this command with sudo. Run `patr runner service install` as your \
				 normal user — it will prompt for your password when needed."
					.to_string(),
			));
		}
		let user = uzers::get_user_by_uid(uid).ok_or_else(|| {
			AppError::RunnerError(format!("Failed to resolve user for UID {uid}"))
		})?;

		let username = user
			.name()
			.to_str()
			.ok_or_else(|| AppError::RunnerError("Username is not valid UTF-8".to_string()))?
			.to_string();

		let group = uzers::get_group_by_gid(user.primary_group_id()).ok_or_else(|| {
			AppError::RunnerError(format!(
				"Failed to resolve group for GID {}",
				user.primary_group_id()
			))
		})?;

		let groupname = group
			.name()
			.to_str()
			.ok_or_else(|| AppError::RunnerError("Group name is not valid UTF-8".to_string()))?
			.to_string();

		let service_name = "patr-docker-runner.service".to_string();
		let service_file_path = format!("/etc/systemd/system/{service_name}");

		let unit_file = format!(
			include_str!("../../../../../../assets/cli/systemd-service.template"),
			username = username,
			groupname = groupname,
			patr_binary = patr_binary.display(),
			config_path = config_path.display(),
			database_dir = database_dir.display(),
		);

		let enable_and_start = match start {
			Some(start) => start,
			None => ctx.interactable() && ctx.ask("Enable and start the service now?", true)?,
		};

		let is_root = uid == 0;

		if !is_root {
			eprintln!(
				"This will use sudo to write {service_file_path} and run systemctl. You may be prompted for your password."
			);
		}

		if is_root {
			std::fs::write(&service_file_path, &unit_file).map_err(|e| {
				AppError::RunnerError(format!(
					"Failed to write service file to {service_file_path}: {e}"
				))
			})?;
		} else {
			let mut child = process::Command::new("sudo")
				.args(["tee", &service_file_path])
				.stdin(Stdio::piped())
				.stdout(Stdio::null())
				.stderr(Stdio::inherit())
				.spawn()
				.map_err(|e| sudo_spawn_error(e, "sudo tee"))?;

			{
				let mut stdin = child.stdin.take().ok_or_else(|| {
					AppError::RunnerError("`sudo tee` did not expose a stdin handle".to_string())
				})?;
				stdin.write_all(unit_file.as_bytes()).map_err(|e| {
					AppError::RunnerError(format!("Failed to pipe unit file to sudo tee: {e}"))
				})?;
				// Dropping the handle here closes the pipe so `tee` sees EOF and
				// exits; otherwise `wait()` can hang.
			}

			let status = child
				.wait()
				.map_err(|e| AppError::RunnerError(format!("Failed to wait for sudo tee: {e}")))?;

			if !status.success() {
				return Err(AppError::RunnerError(format!(
					"Failed to write {service_file_path} via sudo (exit status {status})"
				)));
			}
		}

		eprintln!("Service file written to {service_file_path}");

		if enable_and_start {
			run_systemctl(&["daemon-reload"], is_root)?;
			run_systemctl(&["enable", &service_name], is_root)?;
			run_systemctl(&["start", &service_name], is_root)?;

			Ok(Output {
				text: format!(
					"Patr runner service `{service_name}` installed, enabled, and started."
				),
				json: ApiSuccessResponseBody::empty(),
			})
		} else {
			let manual_commands = format!(
				"To enable and start the service manually, run:\n\
				 sudo systemctl daemon-reload\n\
				 sudo systemctl enable {service_name}\n\
				 sudo systemctl start {service_name}"
			);

			Ok(Output {
				text: format!("Patr runner service `{service_name}` installed.\n{manual_commands}"),
				json: ApiSuccessResponseBody::empty(),
			})
		}
	}
}
