//! `patr runner wait`.

use cli::prelude::*;
use models::api::workspace::runner::*;
use wiremock::{
	Mock,
	matchers::{method, path},
};

use crate::{apply::requests_past_workspace, setup};

/// Run `patr runner wait` with `extra` after it, for a runner called `prod-1`
/// that stays connected.
async fn wait(extra: &[&str]) -> (Result<Output<serde_json::Value>, AppError>, usize) {
	let workspace = Uuid::parse_str("00000000000000000000000000000001").unwrap();
	let runner = Uuid::parse_str("00000000000000000000000000000003").unwrap();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!("/workspace/{workspace}/runner/{runner}")))
		.respond_with(setup::success(GetRunnerInfoResponse {
			runner: WithId::new(
				runner,
				Runner {
					name: "prod-1".to_string(),
					connected: true,
					last_seen: None,
					version: "0.1.0".parse().expect("valid semver"),
				},
			),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(workspace),
		&[&["runner", "wait", &runner.to_string()][..], extra].concat(),
	)
	.await;

	(output, requests_past_workspace(server).await.len())
}

#[tokio::test]
async fn returns_at_once_when_it_is_connected() {
	let (output, reads) = wait(&["--for", "connected"]).await;
	let output = output.unwrap();

	assert_eq!(output.text, "`prod-1` is connected");
	assert_eq!(output.json["runner"]["connected"], true);
	assert_eq!(reads, 1);
}

#[tokio::test]
async fn fails_once_the_timeout_runs_out() {
	let (output, reads) = wait(&["--for", "disconnected", "--timeout", "1"]).await;

	assert!(
		matches!(
			&output,
			Err(AppError::RunnerError(message))
				if message == "`prod-1` wasn't disconnected after 1 seconds, and is still connected"
		),
		"the wait didn't time out: {output:?}"
	);
	assert_eq!(reads, 2);
}

#[tokio::test]
async fn timeout_and_no_timeout_cant_be_given_together() {
	let (output, reads) = wait(&["--for", "connected", "--timeout", "5", "--no-timeout"]).await;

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
async fn needs_what_to_wait_for() {
	let (output, reads) = wait(&[]).await;

	assert!(
		matches!(
			&output,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|missing| missing.flag.as_str()).collect::<Vec<_>>() == ["--for"]
		),
		"the wait went ahead without --for: {output:?}"
	);
	assert_eq!(reads, 0);
}
