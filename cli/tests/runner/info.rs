//! `patr runner info`.

use super::*;
use crate::setup;

#[tokio::test]
async fn says_when_the_runner_is_behind_the_api() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(true, "0.1.0")).await;
	mount_api_version(server, "0.2.0").await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "info", RUNNER_NAME],
	)
	.await
	.expect("runner info failed");

	for shown in [
		RUNNER_NAME,
		&ids.runner.to_string(),
		"✅ Connected",
		"0.1.0 (update available)",
		"Run `patr upgrade` and then `sudo systemctl restart patr-docker-runner` on the runner's host to update it.",
	] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["runner"]["name"], RUNNER_NAME);
}

#[tokio::test]
async fn a_runner_on_the_version_of_the_api_has_nothing_to_update() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(true, "0.2.0")).await;
	mount_api_version(server, "0.2.0").await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "info", RUNNER_NAME],
	)
	.await
	.expect("runner info failed");

	assert!(output.text.contains("0.2.0"), "{}", output.text);
	assert!(!output.text.contains("update"), "{}", output.text);
}

/// A runner has no version until it first connects, so one that never has
/// isn't called outdated.
#[tokio::test]
async fn a_runner_that_never_connected_has_no_version() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(false, "0.0.0")).await;
	mount_api_version(server, "0.2.0").await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "info", RUNNER_NAME],
	)
	.await
	.expect("runner info failed");

	for shown in ["❌ Disconnected", "Unknown"] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert!(!output.text.contains("update"), "{}", output.text);
}
