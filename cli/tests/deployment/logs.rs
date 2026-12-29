//! `patr deployment logs`.

use models::api::workspace::deployment::*;
use time::OffsetDateTime;
use wiremock::{
	Mock,
	matchers::{method, path, query_param},
};

use super::*;
use crate::{
	setup,
	stream::{self, End},
};

#[tokio::test]
async fn asks_for_the_most_recent_lines_that_match() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/deployment/{}/logs",
			ids.workspace, ids.deployment
		)))
		.and(query_param("limit", "20"))
		.and(query_param("search", "boom"))
		.respond_with(setup::success(GetDeploymentLogsResponse {
			logs: vec![DeploymentLog {
				timestamp: OffsetDateTime::UNIX_EPOCH,
				log: "boom".to_string(),
			}],
		}))
		.expect(1)
		.mount(server)
		.await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"logs",
			&ids.deployment.to_string(),
			"--tail",
			"20",
			"--search",
			"boom",
		],
	)
	.await
	.unwrap();

	server.verify().await;
}

#[tokio::test]
async fn refuses_a_search_while_following() {
	let ids = Ids::new();
	setup::reset().await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"logs",
			&ids.deployment.to_string(),
			"--follow",
			"--search",
			"boom",
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		"--search: can't be given with `--follow`"
	);
}

#[tokio::test]
async fn refuses_more_lines_than_the_api_hands_back() {
	let ids = Ids::new();
	setup::reset().await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"logs",
			&ids.deployment.to_string(),
			"-n",
			"501",
		],
	)
	.await
	.unwrap_err();

	assert_eq!(error.to_string(), "--limit: must be between 1 and 500");
}

/// A line logged `seconds` after the epoch.
fn line(seconds: i64, log: &str) -> DeploymentLog {
	DeploymentLog {
		timestamp: OffsetDateTime::UNIX_EPOCH + time::Duration::seconds(seconds),
		log: log.to_string(),
	}
}

/// Run `patr deployment logs` on [`DEPLOYMENT_NAME`] with `args`, as the
/// binary, since what a stream prints is only ever written out.
async fn logs(args: &[&str]) -> std::process::Output {
	let ids = Ids::new();

	setup::run_binary(
		setup::state(ids.workspace),
		&[&["deployment", "logs", DEPLOYMENT_NAME], args].concat(),
	)
	.await
}

/// A line is when it was logged, in UTC, and what was logged, without what
/// could drive the terminal.
#[tokio::test]
async fn prints_each_line_with_when_it_was_logged() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info(true)).await;
	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/deployment/{}/logs",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success(GetDeploymentLogsResponse {
			logs: vec![line(0, "started"), line(61, "\u{1b}[31mfailed\u{1b}[0m")],
		}))
		.mount(server)
		.await;

	let output = logs(&[]).await;

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(
		String::from_utf8_lossy(&output.stdout),
		"1970-01-01T00:00:00Z started\n1970-01-01T00:01:01Z failed\n"
	);
	assert!(stream::opened().is_empty());
}

/// `--follow` is the stream alone, opened with the number of lines to start
/// from: the API sends the newest lines and then each one as it is logged,
/// and the command ends when the API closes the stream.
#[tokio::test]
async fn follow_prints_the_lines_of_the_stream_as_they_come() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info(true)).await;
	stream::script(
		[
			StreamDeploymentLogsServerMsg::LogData {
				logs: vec![line(0, "started"), line(1, "\u{1b}[31mlistening")],
			},
			StreamDeploymentLogsServerMsg::LogData {
				logs: vec![line(2, "ready")],
			},
		],
		End::Closed,
	);

	let output = logs(&["--follow", "-n", "20"]).await;

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(
		String::from_utf8_lossy(&output.stdout),
		"1970-01-01T00:00:00Z started\n1970-01-01T00:00:01Z listening\n1970-01-01T00:00:02Z \
		 ready\n"
	);

	let opened = stream::opened();

	assert_eq!(opened.len(), 1, "{opened:?}");
	assert_eq!(
		opened[0].path,
		format!(
			"/workspace/{}/deployment/{}/logs/stream",
			ids.workspace, ids.deployment
		)
	);
	assert_eq!(
		opened[0].query,
		[
			("startTime".to_string(), String::new()),
			("limit".to_string(), "20".to_string()),
		],
		"the stream wasn't opened with only how many lines to start from"
	);
	assert_eq!(opened[0].token.as_deref(), Some("Bearer patrv1.test-token"));
	assert!(
		!setup::routes(server)
			.await
			.iter()
			.any(|route| route.ends_with("/logs")),
		"the lines on record were asked for as well"
	);
}

/// Under `-o json` and `-o pretty-json` alike, each line is an object on a
/// line of its own, so it can be read as it arrives.
#[tokio::test]
async fn follow_prints_an_object_per_line_as_json() {
	let ids = Ids::new();

	for output_type in ["json", "pretty-json"] {
		let server = setup::reset().await;

		mount_lookups(server, &ids, runner_info(true)).await;
		stream::script(
			[StreamDeploymentLogsServerMsg::LogData {
				logs: vec![line(0, "started"), line(1, "\u{1b}[31mlistening")],
			}],
			End::Closed,
		);

		let output = logs(&["-f", "-o", output_type]).await;
		let stdout = String::from_utf8_lossy(&output.stdout);
		let lines = stdout
			.lines()
			.map(|line| serde_json::from_str::<DeploymentLog>(line).expect("a line isn't JSON"))
			.collect::<Vec<_>>();

		assert!(
			output.status.success(),
			"{}",
			String::from_utf8_lossy(&output.stderr)
		);
		assert_eq!(lines, [line(0, "started"), line(1, "\u{1b}[31mlistening")]);
	}
}

/// Nothing reconnects: a connection that is lost ends the command with an
/// error, after the lines that came before it.
#[tokio::test]
async fn follow_ends_with_an_error_when_the_connection_is_lost() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info(true)).await;
	stream::script(
		[StreamDeploymentLogsServerMsg::LogData {
			logs: vec![line(0, "started")],
		}],
		End::Lost,
	);

	let output = logs(&["--follow"]).await;

	assert!(!output.status.success());
	assert_eq!(
		String::from_utf8_lossy(&output.stdout),
		"1970-01-01T00:00:00Z started\n"
	);
	assert!(
		String::from_utf8_lossy(&output.stderr).contains("the connection to the stream was lost"),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
}

/// On a self-hosted server, the stream is opened under the server's `/api`,
/// as every other request is.
#[tokio::test]
async fn follow_opens_the_stream_of_a_self_hosted_server() {
	let ids = Ids::new();
	let server = setup::reset().await;

	stream::script(
		[StreamDeploymentLogsServerMsg::LogData {
			logs: vec![line(0, "started")],
		}],
		End::Closed,
	);

	let output = setup::run_binary(
		setup::self_hosted_state(ids.workspace),
		&[
			"deployment",
			"logs",
			&ids.deployment.to_string(),
			"--follow",
		],
	)
	.await;

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(
		String::from_utf8_lossy(&output.stdout),
		"1970-01-01T00:00:00Z started\n"
	);

	let opened = stream::opened();

	assert_eq!(opened.len(), 1, "{opened:?}");
	assert_eq!(
		opened[0].path,
		format!(
			"/api/workspace/{}/deployment/{}/logs/stream",
			ids.workspace, ids.deployment
		)
	);
	assert_eq!(opened[0].token.as_deref(), Some("Bearer patrv1.test-token"));
	assert_eq!(
		setup::requests(server)
			.await
			.iter()
			.map(|request| request.url.path().to_string())
			.collect::<Vec<_>>(),
		[format!("/api/workspace/{}", ids.workspace)]
	);
}
