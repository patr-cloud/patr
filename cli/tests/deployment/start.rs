//! `patr deployment start`.

use models::api::workspace::deployment::*;
use wiremock::{
	Mock,
	ResponseTemplate,
	matchers::{method, path},
};

use super::*;
use crate::setup;

/// Run `patr deployment start` with the runner lookup answered by
/// `runner_info`, and assert it sent `starts` start requests.
async fn start(
	runner_info: ResponseTemplate,
	starts: u64,
) -> Result<Output<serde_json::Value>, AppError> {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info).await;
	Mock::given(method("POST"))
		.and(path(format!(
			"/workspace/{}/deployment/{}/start",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success(StartDeploymentResponse))
		.expect(starts)
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["deployment", "start", DEPLOYMENT_NAME],
	)
	.await;

	server.verify().await;

	output
}

#[tokio::test]
async fn names_the_runner_that_will_deploy_it() {
	assert_eq!(
		start(runner_info(true), 1).await.unwrap().text,
		"Start requested. The runner \"prod-1\" will deploy \"my-app\"."
	);
}

#[tokio::test]
async fn says_when_the_runner_is_offline() {
	assert_eq!(
		start(runner_info(false), 1).await.unwrap().text,
		"Start requested. The runner \"prod-1\" is offline, so \"my-app\" will start once it \
		 reconnects."
	);
}

#[tokio::test]
async fn starts_without_runner_details_when_the_runner_is_hidden() {
	assert_eq!(
		start(setup::error(ErrorType::Unauthorized), 1)
			.await
			.unwrap()
			.text,
		"Start requested."
	);
}

#[tokio::test]
async fn does_not_start_when_the_runner_lookup_fails() {
	assert!(matches!(
		start(setup::error(ErrorType::InternalServerError), 0).await,
		Err(AppError::ApiError {
			error: ErrorType::InternalServerError,
			..
		})
	));
}

/// Run `patr deployment start` with `extra` after it, for a deployment that
/// is stopped when the command reads it and then goes through `statuses`,
/// each for one read, and stays in `last`.
async fn start_and_wait(
	statuses: &[DeploymentStatus],
	last: DeploymentStatus,
	extra: &[&str],
) -> (Result<Output<serde_json::Value>, AppError>, usize) {
	let ids = Ids::new();
	let server = setup::reset().await;

	for status in [DeploymentStatus::Observed(
		ObservedDeploymentStatus::Stopped,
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
			"/workspace/{}/deployment/{}/start",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success(StartDeploymentResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[&["deployment", "start", DEPLOYMENT_NAME][..], extra].concat(),
	)
	.await;

	(output, status_reads(server, &ids).await)
}

#[tokio::test]
async fn wait_reads_the_status_until_it_is_running() {
	let (output, reads) = start_and_wait(
		&[DeploymentStatus::Observed(
			ObservedDeploymentStatus::Deploying,
		)],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--wait"],
	)
	.await;

	assert_eq!(
		output.unwrap().text,
		"\"my-app\" is running on the runner \"prod-1\"."
	);
	assert_eq!(reads, 3);
}

#[tokio::test]
async fn wait_keeps_waiting_through_a_failing_status() {
	let (output, reads) = start_and_wait(
		&[DeploymentStatus::Observed(
			ObservedDeploymentStatus::Crashing,
		)],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--wait"],
	)
	.await;

	assert_eq!(
		output.unwrap().text,
		"\"my-app\" is running on the runner \"prod-1\"."
	);
	assert_eq!(reads, 3);
}

#[tokio::test]
async fn wait_fails_only_once_the_timeout_runs_out() {
	let (output, reads) = start_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Crashing),
		&["--wait", "--timeout", "1"],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::RunnerError(message))
				if message == "`my-app` wasn't running after 1 seconds, and is still crashing"
		),
		"the wait didn't time out: {output:?}"
	);
	assert_eq!(reads, 3);
}

#[tokio::test]
async fn timeout_needs_wait() {
	let (output, reads) = start_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--timeout", "5"],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::InvalidInput(message)) if message == "--timeout: it needs --wait"
		),
		"--timeout was taken without --wait: {output:?}"
	);
	assert_eq!(reads, 0);

	let (output, _) = start_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--wait", "--timeout", "0"],
	)
	.await;

	assert!(matches!(output, Err(AppError::InvalidInput(_))));
}

#[tokio::test]
async fn timeout_and_no_timeout_cant_be_given_together() {
	let (output, reads) = start_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--wait", "--timeout", "5", "--no-timeout"],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::InvalidInput(message))
				if message == "--timeout and --no-timeout can't be given together"
		),
		"--timeout was taken with --no-timeout: {output:?}"
	);
	assert_eq!(reads, 0);
}

#[tokio::test]
async fn no_timeout_needs_wait() {
	let (output, reads) = start_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--no-timeout"],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::InvalidInput(message)) if message == "--no-timeout: it needs --wait"
		),
		"--no-timeout was taken without --wait: {output:?}"
	);
	assert_eq!(reads, 0);
}

#[tokio::test]
async fn no_timeout_waits_until_it_is_running() {
	let (output, reads) = start_and_wait(
		&[],
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--wait", "--no-timeout"],
	)
	.await;

	assert_eq!(
		output.unwrap().text,
		"\"my-app\" is running on the runner \"prod-1\"."
	);
	assert_eq!(reads, 2);
}
