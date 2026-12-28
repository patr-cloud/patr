//! `patr runner current`.
//!
//! It reads the runner's config from where `patr runner setup` writes it by
//! default, which is under the home directory, so these run the binary with
//! a home directory of their own.

use std::{
	path::{Path, PathBuf},
	process::{Output, Stdio},
};

use tempfile::TempDir;

use super::setup::{
	Ids,
	OLD_TOKEN,
	mount_runner_info,
	mount_self_hosted_runner_info,
	write_config,
	write_config_for,
};
use crate::setup;

/// Where the runner's config is read from when the home directory is `home`.
fn config_path(home: &Path) -> PathBuf {
	let default = cli::utils::runner_config_path();
	let file_name = default.file_name().expect("the config is a file");

	match dirs::home_dir().and_then(|home| default.strip_prefix(home).ok().map(Path::to_path_buf)) {
		Some(under_home) => home.join(under_home),
		None => home.join(".local/share/patr/cli").join(file_name),
	}
}

/// Run `patr runner current` with `home` as the home directory, and with no
/// login.
async fn current(home: &TempDir) -> Output {
	current_with(home, &[]).await
}

/// Run `patr runner current` with `args` after it, with `home` as the home
/// directory, and with no login.
async fn current_with(home: &TempDir, args: &[&str]) -> Output {
	tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args(["runner", "current"])
		.args(args)
		.env("HOME", home.path())
		.env("CONFIG_PATH", home.path().join("cli.json"))
		.env_remove("XDG_DATA_HOME")
		.env_remove("PATR_OUTPUT_TYPE")
		.env_remove("PATR_SERVER")
		.stdin(Stdio::null())
		.output()
		.await
		.expect("failed to run patr")
}

/// It calls the API as the runner, with the token in the runner's config, so
/// it needs no login.
#[tokio::test]
async fn prints_the_runner_this_host_is_set_up_to_run() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let home = tempfile::tempdir().expect("failed to create a temp dir");
	let config_path = config_path(home.path());

	std::fs::create_dir_all(config_path.parent().expect("the config is in a directory"))
		.expect("failed to create the config directory");
	write_config(&config_path, &ids, ids.runner);
	mount_runner_info(server, &ids, ids.runner, "test-runner", OLD_TOKEN).await;

	let output = current(&home).await;
	let stdout = String::from_utf8_lossy(&output.stdout);

	assert!(
		output.status.success(),
		"runner current failed: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	for shown in [
		config_path.display().to_string(),
		"docker".to_string(),
		ids.workspace.to_string(),
		ids.runner.to_string(),
		"test-runner".to_string(),
		"✅ Connected".to_string(),
	] {
		assert!(stdout.contains(&shown), "`{shown}` isn't in:\n{stdout}");
	}
}

#[tokio::test]
async fn says_when_no_runner_is_set_up_on_this_host() {
	let server = setup::reset().await;
	let home = tempfile::tempdir().expect("failed to create a temp dir");

	let output = current(&home).await;

	assert!(!output.status.success());
	assert!(
		String::from_utf8_lossy(&output.stderr)
			.contains("No runner is configured on this host. Run `patr runner setup`"),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(setup::requests(server).await.is_empty());
}

/// The runner's token belongs to the server in the runner's config, so that
/// is the one the command has to be talking to.
#[tokio::test]
async fn asks_the_server_in_the_runners_config() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let home = tempfile::tempdir().expect("failed to create a temp dir");
	let config_path = config_path(home.path());
	let address = setup::self_hosted().to_string();

	std::fs::create_dir_all(config_path.parent().expect("the config is in a directory"))
		.expect("failed to create the config directory");
	write_config_for(&config_path, &ids, ids.runner, setup::self_hosted());
	mount_self_hosted_runner_info(server, &ids, ids.runner, "test-runner", OLD_TOKEN).await;

	let output = current_with(&home, &["--server", &address]).await;
	let stdout = String::from_utf8_lossy(&output.stdout);

	assert!(
		output.status.success(),
		"runner current failed: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(
		stdout
			.lines()
			.any(|line| line.contains("Server") && line.contains(&address)),
		"{stdout}"
	);
	assert_eq!(
		setup::routes(server).await,
		[format!(
			"GET /api/workspace/{}/runner/{}",
			ids.workspace, ids.runner
		)]
	);
}

/// So a command that talks to another one is refused, whether `--server`
/// named it or not, and the runner's token is sent nowhere.
#[tokio::test]
async fn refuses_a_server_that_is_not_the_runners() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let home = tempfile::tempdir().expect("failed to create a temp dir");
	let config_path = config_path(home.path());
	let address = setup::self_hosted().to_string();

	std::fs::create_dir_all(config_path.parent().expect("the config is in a directory"))
		.expect("failed to create the config directory");
	write_config(&config_path, &ids, ids.runner);
	mount_runner_info(server, &ids, ids.runner, "test-runner", OLD_TOKEN).await;
	mount_self_hosted_runner_info(server, &ids, ids.runner, "test-runner", OLD_TOKEN).await;

	let output = current_with(&home, &["--server", &address]).await;

	assert!(!output.status.success());
	assert!(
		String::from_utf8_lossy(&output.stderr).contains(&format!(
			"--server: the runner on this host is set up for {cloud}, and its token is only \
			 used there. Pass `--server {cloud}`",
			cloud = cli::prelude::Instance::Cloud
		)),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(setup::requests(server).await.is_empty());

	write_config_for(&config_path, &ids, ids.runner, setup::self_hosted());

	let output = current(&home).await;

	assert!(!output.status.success());
	assert!(
		String::from_utf8_lossy(&output.stderr).contains(&format!(
			"--server: the runner on this host is set up for {address}, and its token is only \
			 used there. Pass `--server {address}`"
		)),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(setup::requests(server).await.is_empty());
}
