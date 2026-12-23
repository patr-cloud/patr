//! `patr deployment logs`.

use models::api::workspace::deployment::*;
use time::OffsetDateTime;
use wiremock::{
	Mock,
	matchers::{method, path, query_param},
};

use super::*;
use crate::setup;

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
