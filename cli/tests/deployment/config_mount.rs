//! `patr deployment config-mount`.

use std::process::Stdio;

use models::api::workspace::deployment::*;

use super::*;
use crate::{apply::assert_no_writes, setup};

/// A file that ends with a newline, and holds an escape sequence.
const WITH_NEWLINE: &[u8] = b"key = 1\n\x1b[31mred\n";
/// A file that doesn't end with a newline.
const WITHOUT_NEWLINE: &[u8] = b"key = 1";
/// A file that isn't text.
const NOT_TEXT: &[u8] = &[0xff, 0xfe, b'\n', 0x00];

/// Mount a deployment whose config mounts hold [`WITH_NEWLINE`],
/// [`WITHOUT_NEWLINE`] and [`NOT_TEXT`].
async fn mount_config_mounts(server: &MockServer, ids: &Ids) {
	let deployment = WithId::new(
		ids.deployment,
		external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "1.27"),
	);

	mount_deployment_list(server, ids.workspace, vec![deployment.clone()]).await;
	mount_deployment_info(
		server,
		ids.workspace,
		deployment,
		DeploymentRunningDetails {
			config_mounts: [
				("/etc/app.conf", WITH_NEWLINE),
				("/etc/app.txt", WITHOUT_NEWLINE),
				("/etc/app.bin", NOT_TEXT),
			]
			.into_iter()
			.map(|(path, contents)| (path.to_string(), Base64String::from(contents)))
			.collect(),
			..running_details_with_volume()
		},
	)
	.await;
}

/// Run `patr deployment config-mount` for `path`, with `extra` before it.
async fn config_mount(path: &str, extra: &[&str]) -> Result<Output<serde_json::Value>, AppError> {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_config_mounts(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			extra,
			&[
				"deployment",
				"config-mount",
				DEPLOYMENT_NAME,
				"--path",
				path,
			][..],
		]
		.concat(),
	)
	.await;

	assert_no_writes(server).await;

	output
}

/// What the binary writes to stdout for each config mount is what the mount
/// holds, byte for byte. This runs the binary, since that is the only way to
/// read what it wrote.
#[tokio::test]
async fn writes_the_contents_exactly_as_they_are() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let dir = tempfile::tempdir().expect("failed to create a temp dir");
	let state_path = dir.path().join("cli.json");

	mount_config_mounts(server, &ids).await;
	std::fs::write(
		&state_path,
		serde_json::to_string(&setup::state(ids.workspace)).unwrap(),
	)
	.expect("failed to write the CLI state");

	for (path, contents) in [
		("/etc/app.conf", WITH_NEWLINE),
		("/etc/app.txt", WITHOUT_NEWLINE),
		("/etc/app.bin", NOT_TEXT),
	] {
		let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
			.args(["deployment", "config-mount", DEPLOYMENT_NAME, "-p", path])
			.env("HOME", dir.path())
			.env("CONFIG_PATH", &state_path)
			.env_remove("PATR_TOKEN")
			.env_remove("PATR_WORKSPACE")
			.env_remove("PATR_OUTPUT_TYPE")
			.stdin(Stdio::null())
			.output()
			.await
			.expect("failed to run patr");

		assert!(
			output.status.success(),
			"`{path}` wasn't printed: {}",
			String::from_utf8_lossy(&output.stderr)
		);
		assert_eq!(output.stdout, contents, "`{path}` wasn't written as it is");
	}
}

#[tokio::test]
async fn json_holds_the_path_and_the_contents() {
	for (path, contents) in [("/etc/app.conf", WITH_NEWLINE), ("/etc/app.bin", NOT_TEXT)] {
		let output = config_mount(path, &["-o", "json"]).await.unwrap();

		assert_eq!(output.json["path"], path);
		assert_eq!(
			serde_json::from_value::<Base64String>(output.json["contents"].clone())
				.unwrap()
				.into_vec(),
			contents
		);
	}
}

#[tokio::test]
async fn hands_back_the_contents_as_text() {
	assert_eq!(
		config_mount("/etc/app.conf", &[]).await.unwrap().text,
		String::from_utf8_lossy(WITH_NEWLINE)
	);
}

#[tokio::test]
async fn refuses_a_path_that_isnt_mounted() {
	let output = config_mount("/etc/other.conf", &[]).await;

	assert!(
		matches!(
			&output,
			Err(AppError::NotFound { kind, name })
				if kind == "config mount" && name == "/etc/other.conf"
		),
		"a path that isn't mounted wasn't refused: {output:?}"
	);
}
