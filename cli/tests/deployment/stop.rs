//! `patr deployment stop`.

use models::api::workspace::deployment::*;
use wiremock::{
	Mock,
	ResponseTemplate,
	matchers::{method, path},
};

use super::*;
use crate::setup;

/// Run `patr deployment stop` with the runner lookup answered by
/// `runner_info`, and assert it sent `stops` stop requests.
async fn stop(
	runner_info: ResponseTemplate,
	stops: u64,
) -> Result<Output<serde_json::Value>, AppError> {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info).await;
	Mock::given(method("POST"))
		.and(path(format!(
			"/workspace/{}/deployment/{}/stop",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success(StopDeploymentResponse))
		.expect(stops)
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["deployment", "stop", DEPLOYMENT_NAME],
	)
	.await;

	server.verify().await;

	output
}

#[tokio::test]
async fn names_the_runner_that_will_shut_it_down() {
	assert_eq!(
		stop(runner_info(true), 1).await.unwrap().text,
		"Stop requested. The runner \"prod-1\" will shut down \"my-app\". Its volumes are \
		 kept."
	);
}

#[tokio::test]
async fn says_when_the_runner_is_offline() {
	assert_eq!(
		stop(runner_info(false), 1).await.unwrap().text,
		"Stop requested. The runner \"prod-1\" is offline, so \"my-app\" will stop once it \
		 reconnects."
	);
}

#[tokio::test]
async fn stops_without_runner_details_when_the_runner_is_hidden() {
	assert_eq!(
		stop(setup::error(ErrorType::Unauthorized), 1)
			.await
			.unwrap()
			.text,
		"Stop requested."
	);
}

#[tokio::test]
async fn does_not_stop_when_the_runner_lookup_fails() {
	assert!(matches!(
		stop(setup::error(ErrorType::InternalServerError), 0).await,
		Err(AppError::ApiError {
			error: ErrorType::InternalServerError,
			..
		})
	));
}

/// Run `patr deployment stop --wait` with `extra` after it, for a deployment
/// that is running when the command reads it and then goes through
/// `statuses`, each for one read, and stays in `last`.
async fn stop_and_wait(
	statuses: &[DeploymentStatus],
	last: DeploymentStatus,
	extra: &[&str],
) -> (Result<Output<serde_json::Value>, AppError>, usize) {
	let ids = Ids::new();
	let server = setup::reset().await;

	for status in [DeploymentStatus::Observed(
		ObservedDeploymentStatus::Running,
	)]
	.iter()
	.chain(statuses)
	{
		mount_status(server, &ids, *status, Some(1)).await;
	}
	mount_status(server, &ids, last, None).await;
	mount_lookups(server, &ids, runner_info(true)).await;
	Mock::given(method("POST"))
		.and(path(format!(
			"/workspace/{}/deployment/{}/stop",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success(StopDeploymentResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			&["deployment", "stop", DEPLOYMENT_NAME, "--wait"][..],
			extra,
		]
		.concat(),
	)
	.await;

	(output, status_reads(server, &ids).await)
}

#[tokio::test]
async fn wait_reads_the_status_until_it_is_stopped() {
	let (output, reads) = stop_and_wait(
		&[DeploymentStatus::Stopping],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped),
		&[],
	)
	.await;

	assert_eq!(
		output.unwrap().text,
		"\"my-app\" is stopped. Its volumes are kept."
	);
	assert_eq!(reads, 3);
}

#[tokio::test]
async fn wait_fails_only_once_the_timeout_runs_out() {
	let (output, reads) = stop_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		&["--timeout", "1"],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::RunnerError(message))
				if message == "`my-app` wasn't stopped after 1 seconds, and is still deploying"
		),
		"the wait didn't time out: {output:?}"
	);
	assert_eq!(reads, 3);
}

#[tokio::test]
async fn does_nothing_when_the_saved_workspace_cant_be_read() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}", ids.workspace)))
		.respond_with(setup::error(ErrorType::ResourceDoesNotExist))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["deployment", "stop", DEPLOYMENT_NAME],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::ApiError {
				error: ErrorType::ResourceDoesNotExist,
				..
			})
		),
		"the stop went ahead in a workspace that couldn't be read: {output:?}"
	);
	assert!(
		crate::apply::requests_past_workspace(server)
			.await
			.is_empty()
	);
}
