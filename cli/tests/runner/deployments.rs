//! `patr runner deployments`.

use cli::prelude::*;

use crate::{
	apply::{RUNNER_NAME, mount_runner},
	deployment::list::{
		assert_images,
		assert_status_labels,
		mount_deployment_pages,
		mount_deployment_per_registry,
		mount_deployment_per_status,
		mount_runner_info,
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
