//! `patr deployment wait`.

use models::api::workspace::deployment::*;

use super::*;
use crate::setup;

/// Run `patr deployment wait` with `extra` after it, for a deployment that
/// stays in `status`.
async fn wait(
	status: DeploymentStatus,
	extra: &[&str],
) -> (Result<Output<serde_json::Value>, AppError>, usize) {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_status(server, &ids, status, None).await;
	mount_lookups(server, &ids, runner_info(true)).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[&["deployment", "wait", DEPLOYMENT_NAME][..], extra].concat(),
	)
	.await;

	(output, status_reads(server, &ids).await)
}

#[tokio::test]
async fn returns_at_once_when_it_is_in_the_status() {
	let (output, reads) = wait(
		DeploymentStatus::Observed(ObservedDeploymentStatus::HealthCheckFailing),
		&["--for", "health_check_failing", "--no-timeout"],
	)
	.await;
	let output = output.unwrap();

	assert_eq!(output.text, "`my-app` is health check failing");
	assert_eq!(output.json["status"], "healthCheckFailing");
	assert_eq!(output.json["name"], "my-app");
	assert_eq!(reads, 1);
}

#[tokio::test]
async fn fails_once_the_timeout_runs_out() {
	let (output, reads) = wait(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--for", "stopped", "--timeout", "1"],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::RunnerError(message))
				if message == "`my-app` wasn't stopped after 1 seconds, and is still running"
		),
		"the wait didn't time out: {output:?}"
	);
	assert_eq!(reads, 2);
}

#[tokio::test]
async fn timeout_and_no_timeout_cant_be_given_together() {
	let (output, reads) = wait(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&["--for", "running", "--timeout", "5", "--no-timeout"],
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
async fn waits_for_any_one_of_the_statuses() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_status(
		server,
		&ids,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		Some(1),
	)
	.await;
	mount_status(
		server,
		&ids,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Crashing),
		None,
	)
	.await;
	mount_lookups(server, &ids, runner_info(true)).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"wait",
			DEPLOYMENT_NAME,
			"--for",
			"running,crashing",
			"--for",
			"stopping",
		],
	)
	.await
	.unwrap();

	assert_eq!(output.text, "`my-app` is crashing");
	assert_eq!(output.json["status"], "crashing");
	assert_eq!(status_reads(server, &ids).await, 2);
}

#[tokio::test]
async fn timeout_names_every_status_it_waited_for() {
	let (output, _) = wait(
		DeploymentStatus::Unreachable,
		&[
			"--for",
			"running",
			"--for",
			"image_pull_failed",
			"--timeout",
			"1",
		],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::RunnerError(message))
				if message == "`my-app` wasn't running or image pull failed after 1 seconds, and \
					is still unreachable"
		),
		"the wait didn't time out: {output:?}"
	);
}

#[tokio::test]
async fn takes_a_status_as_models_spells_it() {
	let (output, reads) = wait(
		DeploymentStatus::Observed(ObservedDeploymentStatus::InvalidArchitecture),
		&["--for", "invalid_architecture"],
	)
	.await;

	assert_eq!(output.unwrap().text, "`my-app` is invalid architecture");
	assert_eq!(reads, 1);

	let (output, _) = wait(DeploymentStatus::Unreachable, &["--for", "unreachable"]).await;

	assert_eq!(output.unwrap().text, "`my-app` is unreachable");
}

#[tokio::test]
async fn refuses_a_status_a_deployment_cant_be_in() {
	for status in [
		"healthy",
		"invalid-architecture",
		"healthCheckFailing",
		"running,nope",
	] {
		let (output, reads) = wait(
			DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
			&["--for", status],
		)
		.await;

		assert!(
			matches!(
				&output,
				Err(AppError::InvalidInput(message))
					if message.starts_with("--for: `") && message.contains("isn't a deployment status")
			),
			"`{status}` wasn't refused: {output:?}"
		);
		assert_eq!(reads, 0);
	}
}

#[tokio::test]
async fn needs_a_deployment_and_a_status_to_wait_for() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let output = setup::run(setup::state(ids.workspace), &["deployment", "wait"]).await;

	assert!(
		matches!(
			&output,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|missing| missing.flag.as_str()).collect::<Vec<_>>() ==
					["<DEPLOYMENT>", "--for"]
		),
		"the wait went ahead without a deployment: {output:?}"
	);
	assert!(
		crate::apply::requests_past_workspace(server)
			.await
			.is_empty()
	);

	let (output, reads) = wait(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		&[],
	)
	.await;

	assert!(
		matches!(
			&output,
			Err(AppError::MissingInput { flags })
				if matches!(&flags[..], [missing] if missing.flag == "--for")
		),
		"the wait went ahead without --for: {output:?}"
	);
	assert_eq!(reads, 0);
}
