use std::{path::Path, process};

use crate::prelude::*;

/// Uninstall the Patr CLI from this host
#[derive(Command)]
#[command(form = false)]
pub struct Uninstall {
	/// Skip the layer-1 confirmation prompt.
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
	/// Also tear down resources managed by Patr runners on this host
	/// (`docker swarm leave --force`). Implies `-y`.
	#[tui(flag)]
	pub purge: Confirmation,
}

impl Command for Uninstall {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { yes, purge } = self;

		if cfg!(feature = "package-managed") {
			eprintln!("uninstall is disabled for this build of patr");
			eprintln!("this CLI is managed by your package manager — use it to uninstall");
			return Ok(Output {
				text: String::new(),
				json: ApiSuccessResponseBody::empty(),
			});
		}

		let current_exe = std::env::current_exe().map_err(|e| {
			AppError::RunnerError(format!("Failed to determine current binary: {e}"))
		})?;

		let cli_config_path = crate::utils::config_local_dir();
		let runner_configs = Some(crate::utils::runner_config_path())
			.filter(|p| p.exists())
			.into_iter()
			.collect::<Vec<_>>();
		let runner_databases = ["db", "db-wal", "db-shm"]
			.into_iter()
			.map(|extension| crate::utils::runner_config_path().with_extension(extension))
			.filter(|p| p.exists())
			.collect::<Vec<_>>();

		// Layer 1 confirm (unless -y or --purge).
		if !purge.given {
			if !yes.given && ctx.interactable() {
				eprintln!("This will remove:");
				if cli_config_path.exists() {
					eprintln!("  - CLI config ({})", cli_config_path.display());
				}
				for p in &runner_configs {
					eprintln!("  - Runner config ({})", p.display());
				}
				for p in &runner_databases {
					eprintln!("  - Runner database ({})", p.display());
				}
				if !runner_configs.is_empty() && Path::new("/run/systemd/system").exists() {
					eprintln!("  - Installed systemd services for the above runners, if any");
				}
				eprintln!("  - The patr binary at {}", current_exe.display());
			}
			ctx.confirm("Continue?", &yes)?;
		}

		// Layer 1: remove the installed systemd service, if we found a runner
		// config on disk. Logic mirrors `runner service uninstall` but runs
		// non-interactively here.
		if Path::new("/run/systemd/system").exists() {
			let is_root = uzers::get_current_uid() == 0;
			if !is_root && !runner_configs.is_empty() {
				eprintln!(
					"This will use sudo to stop/remove installed systemd services. You may be prompted for your password."
				);
			}
			if !runner_configs.is_empty() {
				let service_name = "patr-docker-runner.service".to_string();
				let service_file_path = format!("/etc/systemd/system/{service_name}");

				// Lenient stop.
				let mut stop_cmd = if is_root {
					process::Command::new("systemctl")
				} else {
					let mut c = process::Command::new("sudo");
					c.arg("systemctl");
					c
				};
				stop_cmd.args(["stop", &service_name]);
				if let Err(e) = stop_cmd.status() {
					eprintln!("systemctl stop {service_name}: {e} (continuing)");
				}

				// Lenient disable.
				let mut disable_cmd = if is_root {
					process::Command::new("systemctl")
				} else {
					let mut c = process::Command::new("sudo");
					c.arg("systemctl");
					c
				};
				disable_cmd.args(["disable", &service_name]);
				if let Err(e) = disable_cmd.status() {
					eprintln!("systemctl disable {service_name}: {e} (continuing)");
				}

				let rm_ok = if is_root {
					std::fs::remove_file(&service_file_path)
						.or_else(|e| {
							if e.kind() == std::io::ErrorKind::NotFound {
								Ok(())
							} else {
								Err(e)
							}
						})
						.map_err(|e| format!("Failed to remove {service_file_path}: {e}"))
				} else {
					process::Command::new("sudo")
						.args(["rm", "-f", &service_file_path])
						.status()
						.map_err(|e| format!("Failed to run sudo rm: {e}"))
						.and_then(|s| {
							if s.success() {
								Ok(())
							} else {
								Err(format!("sudo rm exited with {s}"))
							}
						})
				};
				if let Err(e) = rm_ok {
					eprintln!("Warning: {e}");
				}
			}

			// One daemon-reload after all services removed.
			if !runner_configs.is_empty() {
				let _ = if is_root {
					process::Command::new("systemctl")
				} else {
					let mut c = process::Command::new("sudo");
					c.arg("systemctl");
					c
				}
				.arg("daemon-reload")
				.status();
			}
		}

		// Remove runner config and database files.
		for path in runner_configs.iter().chain(&runner_databases) {
			if let Err(e) = std::fs::remove_file(path) &&
				e.kind() != std::io::ErrorKind::NotFound
			{
				eprintln!("Warning: failed to remove {}: {e}", path.display());
			}
		}

		// Remove the CLI state file.
		if cli_config_path.exists() &&
			let Err(e) = std::fs::remove_file(&cli_config_path)
		{
			eprintln!(
				"Warning: failed to remove {}: {e}",
				cli_config_path.display()
			);
		}

		// Remove the binary last (it's the one executing this code). Try
		// self_delete first — falls back to `sudo rm` when the path is
		// root-owned (typical for /usr/local/bin).
		match self_replace::self_delete() {
			Ok(()) => {}
			Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => {
				eprintln!(
					"Removing {} (may prompt for your password).",
					current_exe.display()
				);
				let status = process::Command::new("sudo")
					.args(["rm", "-f"])
					.arg(&current_exe)
					.status()
					.map_err(|e| match e.kind() {
						std::io::ErrorKind::NotFound => AppError::RunnerError(
							"sudo not found on PATH. Remove the binary manually.".to_string(),
						),
						_ => AppError::RunnerError(format!("Failed to run sudo rm: {e}")),
					})?;
				if !status.success() {
					return Err(AppError::RunnerError(format!(
						"sudo rm {} exited with {status}",
						current_exe.display()
					)));
				}
			}
			Err(err) => {
				return Err(AppError::RunnerError(format!(
					"Failed to delete running binary: {err}"
				)));
			}
		}

		// Layer 2: tear down runner-managed resources (docker swarm). It runs
		// last, so declining it only skips the teardown.
		if purge.given || ctx.interactable() {
			if !purge.given {
				eprintln!();
				eprintln!("Also tear down resources managed by Patr runners on this host?");
				eprintln!();
				eprintln!("This will run `docker swarm leave --force`.");
				eprintln!();
				eprintln!("Affected: services managed by this host's Docker swarm");
				eprintln!("(including Patr deployments running on this runner).");
				eprintln!(
					"Not affected: standalone containers running via `docker run` outside the swarm."
				);
				eprintln!();
			}
			ctx.confirm("Continue?", &purge)?;

			eprintln!("Running `docker swarm leave --force`...");
			match process::Command::new("docker")
				.args(["swarm", "leave", "--force"])
				.status()
			{
				Ok(status) if status.success() => {}
				Ok(status) => {
					eprintln!("docker swarm leave exited with {status}.");
				}
				Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
					eprintln!("docker not found on PATH — skipping swarm cleanup.");
				}
				Err(e) => {
					eprintln!("Failed to run docker: {e}.");
				}
			}
		}

		Ok(Output {
			text: "Patr CLI uninstalled.".to_string(),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
