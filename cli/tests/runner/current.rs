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

use super::setup::{Ids, OLD_TOKEN, mount_runner_info, write_config};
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
	tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args(["runner", "current"])
		.env("HOME", home.path())
		.env("CONFIG_PATH", home.path().join("cli.json"))
		.env_remove("XDG_DATA_HOME")
		.env_remove("PATR_OUTPUT_TYPE")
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
