//! `patr runner deployments`.

use std::path::Path;

use cli::prelude::*;

use super::setup::{Ids as SetupIds, OLD_TOKEN, write_config, write_config_for};
use crate::{
	apply::{RUNNER_NAME, mount_runner},
	deployment::list::{
		assert_images,
		assert_status_labels,
		mount_deployment_pages,
		mount_deployment_per_registry,
		mount_deployment_per_status,
		mount_runner_info,
		mount_self_hosted_deployment,
	},
	setup,
};

struct Ids {
	workspace: Uuid,
	runner: Uuid,
	machine_type: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: Uuid::parse_str("00000000000000000000000000000001").unwrap(),
			runner: Uuid::parse_str("00000000000000000000000000000002").unwrap(),
			machine_type: Uuid::parse_str("00000000000000000000000000000003").unwrap(),
		}
	}
}

#[tokio::test]
async fn shows_a_label_for_every_status() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_per_status(server, ids.workspace, ids.runner, ids.machine_type).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "deployments", "--runner", RUNNER_NAME],
	)
	.await
	.expect("listing the runner's deployments failed");

	assert_status_labels(&output.text);
}

#[tokio::test]
async fn shows_the_image_of_each_kind_of_registry() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_per_registry(server, ids.workspace, ids.runner, ids.machine_type).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "deployments", "--runner", RUNNER_NAME],
	)
	.await
	.expect("listing the runner's deployments failed");

	assert_images(&output, ids.workspace);
}

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_pages(server, ids.workspace, ids.runner, ids.machine_type, 45).await;
	mount_runner_info(server, ids.workspace, ids.runner).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "deployments", "--runner", RUNNER_NAME],
	)
	.await
	.expect("listing the runner's deployments failed");

	assert_eq!(
		setup::pages_read(server, &format!("/workspace/{}/deployment", ids.workspace)).await,
		["0", "1", "2"]
	);
	assert_eq!(
		output.json["deployments"].as_array().map(Vec::len),
		Some(45)
	);
}

/// Without `--runner`, it lists as the runner this host is set up to run,
/// with the token in that runner's config, on the server in it, which the
/// command has to be talking to. It shows an image in the Patr registry at
/// that server's address.
#[tokio::test]
async fn lists_as_the_runner_on_the_server_in_its_config() {
	let ids = SetupIds::new();
	let server = setup::reset().await;
	let dir = tempfile::tempdir().expect("failed to create a temp dir");
	let config_path = dir.path().join("runner.json");

	write_config_for(&config_path, &ids, ids.runner, setup::self_hosted());

	let image =
		mount_self_hosted_deployment(server, ids.workspace, ids.runner, setup::uuid(3)).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"runner",
			"deployments",
			"-c",
			&config_path.display().to_string(),
			"--server",
			&setup::self_hosted().to_string(),
		],
	)
	.await
	.expect("listing the runner's deployments failed");

	assert!(output.text.contains(&image), "{}", output.text);

	let requests = setup::requests(server).await;

	assert!(!requests.is_empty());
	for request in requests {
		assert!(
			request.url.path().starts_with("/api/"),
			"{}",
			request.url.path()
		);
		assert_eq!(
			request.headers.get("authorization").unwrap(),
			format!("Bearer {OLD_TOKEN}").as_str()
		);
	}
}

/// The runner's token is only used on the server in the runner's config, so
/// a command that talks to another one is refused before anything is sent,
/// whether `--server` named it or not.
#[tokio::test]
async fn refuses_a_server_that_is_not_the_runners() {
	let ids = SetupIds::new();
	let server = setup::reset().await;
	let dir = tempfile::tempdir().expect("failed to create a temp dir");
	let config_path = dir.path().join("runner.json");
	let address = setup::self_hosted().to_string();

	write_config(Path::new(&config_path), &ids, ids.runner);

	let error = setup::run(
		AppState::default(),
		&[
			"runner",
			"deployments",
			"-c",
			&config_path.display().to_string(),
			"--server",
			&address,
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!(
			"--server: the runner on this host is set up for {cloud}, and its token is only \
			 used there. Pass `--server {cloud}`",
			cloud = Instance::Cloud
		)
	);
	assert!(setup::requests(server).await.is_empty());

	write_config_for(&config_path, &ids, ids.runner, setup::self_hosted());

	let error = setup::run(
		AppState::default(),
		&[
			"runner",
			"deployments",
			"-c",
			&config_path.display().to_string(),
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!(
			"--server: the runner on this host is set up for {address}, and its token is only \
			 used there. Pass `--server {address}`"
		)
	);
	assert!(setup::requests(server).await.is_empty());
}
