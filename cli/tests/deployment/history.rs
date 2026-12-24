//! `patr deployment history` and `patr deployment revert`.

use models::api::workspace::deployment::{deploy_history::*, *};
use time::macros::datetime;
use wiremock::{
	Mock,
	matchers::{method, path},
};

use super::*;
use crate::{
	apply::{assert_no_writes, requests},
	setup,
};

/// The image [`DEPLOYMENT_NAME`] runs now.
const LIVE: &str = "sha256:a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
/// An image it ran before, whose digest starts as [`LIVE`]'s does.
const PREVIOUS: &str = "sha256:a1b2c3d4ffff0718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";

/// Mount [`DEPLOYMENT_NAME`] running [`LIVE`], and its history of [`LIVE`]
/// and [`PREVIOUS`].
async fn mount_history(server: &MockServer, ids: &Ids) {
	let deployment = WithId::new(
		ids.deployment,
		Deployment {
			current_live_digest: Some(LIVE.to_string()),
			..external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "1.27")
		},
	);

	mount_deployment_list(server, ids.workspace, vec![deployment.clone()]).await;
	mount_deployment_info(
		server,
		ids.workspace,
		deployment,
		running_details_with_volume(),
	)
	.await;
	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/deployment/{}/deploy-history",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success_list(
			ListDeploymentDeployHistoryResponse {
				deploys: vec![
					DeploymentDeployHistory {
						image_digest: LIVE.to_string(),
						created: datetime!(2026-12-02 10:00 UTC),
					},
					DeploymentDeployHistory {
						image_digest: PREVIOUS.to_string(),
						created: datetime!(2026-12-01 10:00 UTC),
					},
				],
			},
			2,
		))
		.mount(server)
		.await;
}

/// The requests that changed something, as `METHOD path`.
async fn writes(server: &MockServer) -> Vec<String> {
	requests(server)
		.await
		.iter()
		.filter(|req| req.method.as_str() != "GET")
		.map(|req| format!("{} {}", req.method, req.url.path()))
		.collect()
}

#[tokio::test]
async fn list_marks_the_image_that_is_live() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_history(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["deployment", "history", "list", "-d", DEPLOYMENT_NAME],
	)
	.await
	.unwrap();

	let rows = output
		.text
		.lines()
		.filter(|line| line.contains("a1b2c3d4e5f6") || line.contains("a1b2c3d4ffff"))
		.collect::<Vec<_>>();

	assert_eq!(rows.len(), 2, "{}", output.text);
	assert!(rows[0].contains("a1b2c3d4e5f6") && rows[0].contains("live"));
	assert!(rows[1].contains("a1b2c3d4ffff") && !rows[1].contains("live"));
	assert!(!output.text.contains("sha256:"));
	assert_eq!(output.json["deploys"][0]["imageDigest"], LIVE);
	assert_eq!(output.json["deploys"][1]["imageDigest"], PREVIOUS);
	assert_no_writes(server).await;
}

#[tokio::test]
async fn revert_takes_the_start_of_a_digest() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_history(server, &ids).await;
	Mock::given(method("POST"))
		.respond_with(setup::success(RevertDeploymentResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"revert",
			DEPLOYMENT_NAME,
			"--to",
			"a1b2c3d4ff",
			"-y",
		],
	)
	.await
	.unwrap();

	assert_eq!(
		output.text,
		format!("Revert requested. `my-app` goes back to the image `{PREVIOUS}`.")
	);
	assert_eq!(
		writes(server).await,
		[format!(
			"POST /workspace/{}/deployment/{}/deploy-history/{PREVIOUS}/revert",
			ids.workspace, ids.deployment
		)]
	);
}

#[tokio::test]
async fn revert_refuses_a_digest_it_cant_tell_apart() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_history(server, &ids).await;

	for (to, refused) in [
		("a1b2c3d", "--to: more than one"),
		("sha256:a1b2c3d", "--to: more than one"),
		("a1b2c3", "--to: give at least the first 7 characters"),
		("sha256:", "--to: give at least the first 7 characters"),
		("", "--to: give at least the first 7 characters"),
	] {
		let output = setup::run(
			setup::state(ids.workspace),
			&["deployment", "revert", DEPLOYMENT_NAME, "--to", to, "-y"],
		)
		.await;

		assert!(
			matches!(
				&output,
				Err(AppError::InvalidInput(message)) if message.starts_with(refused)
			),
			"`{to}` wasn't refused: {output:?}"
		);
	}

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"revert",
			DEPLOYMENT_NAME,
			"--to",
			"fffffff",
			"-y",
		],
	)
	.await;

	assert!(
		matches!(&output, Err(AppError::NotFound { name, .. }) if name == "fffffff"),
		"an unknown digest wasn't refused: {output:?}"
	);
	assert_no_writes(server).await;
}

#[tokio::test]
async fn delete_takes_the_start_of_a_digest() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_history(server, &ids).await;
	Mock::given(method("DELETE"))
		.respond_with(setup::success(DeleteDeploymentDeployHistoryResponse))
		.mount(server)
		.await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"history",
			"delete",
			"-d",
			DEPLOYMENT_NAME,
			"sha256:a1b2c3d4ff",
			"-y",
		],
	)
	.await
	.unwrap();

	assert_eq!(
		writes(server).await,
		[format!(
			"DELETE /workspace/{}/deployment/{}/deploy-history/{PREVIOUS}",
			ids.workspace, ids.deployment
		)]
	);
}
