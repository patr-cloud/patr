//! `patr runner logs`.

use wiremock::matchers::query_param;

use super::*;
use crate::setup;

#[tokio::test]
async fn asks_for_the_most_recent_lines_that_match() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(true, "0.1.0")).await;
	Mock::given(method("GET"))
		.and(path(format!("{}/logs", ids.route())))
		.and(query_param("limit", "20"))
		.and(query_param("search", "boom"))
		.respond_with(setup::success(GetRunnerLogsResponse {
			logs: vec![RunnerLog {
				timestamp: OffsetDateTime::UNIX_EPOCH,
				log: "boom".to_string(),
			}],
		}))
		.expect(1)
		.mount(server)
		.await;

	setup::run(
		setup::state(ids.workspace),
		&["runner", "logs", RUNNER_NAME, "--tail", "20", "-s", "boom"],
	)
	.await
	.expect("runner logs failed");

	server.verify().await;
}

/// Without `--limit` it asks for the last 100 lines.
#[tokio::test]
async fn asks_for_a_hundred_lines_unless_told_otherwise() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!("{}/logs", ids.route())))
		.and(query_param("limit", "100"))
		.respond_with(setup::success(GetRunnerLogsResponse { logs: vec![] }))
		.expect(1)
		.mount(server)
		.await;

	setup::run(
		setup::state(ids.workspace),
		&["runner", "logs", &ids.runner.to_string()],
	)
	.await
	.expect("runner logs failed");

	server.verify().await;
}

#[tokio::test]
async fn refuses_a_search_while_following_and_a_limit_the_api_does_not_take() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let runner_id = ids.runner.to_string();

	for (args, message) in [
		(
			["--follow", "--search", "boom"].as_slice(),
			"--search: can't be given with `--follow`",
		),
		(
			["-n", "501"].as_slice(),
			"--limit: must be between 1 and 500",
		),
		(["-n", "0"].as_slice(), "--limit: must be between 1 and 500"),
	] {
		let error = setup::run(
			setup::state(ids.workspace),
			&[&["runner", "logs", &runner_id], args].concat(),
		)
		.await
		.unwrap_err();

		assert_eq!(error.to_string(), message);
	}
	assert!(setup::routes(server).await.is_empty());
}
