//! `patr runners`.

use cli::prelude::*;
use models::api::{GetVersionResponse, workspace::runner::*};
use wiremock::{
	Mock,
	Request,
	matchers::{method, path, path_regex},
};

use crate::setup;

#[tokio::test]
async fn reads_every_page() {
	let workspace_id = Uuid::parse_str("00000000000000000000000000000001").unwrap();
	let server = setup::reset().await;
	let route = format!("/workspace/{workspace_id}/runner");

	let runner = |name: String| Runner {
		name,
		connected: true,
		last_seen: None,
		version: "0.1.0".parse().expect("valid semver"),
	};

	setup::mount_pages(server, &route, 45, move |page| {
		ListRunnersForWorkspaceResponse {
			runners: page
				.map(|index| {
					WithId::new(
						Uuid::parse_str(&format!("{:032x}", 0x100 + index)).unwrap(),
						runner(format!("runner-{index}")),
					)
				})
				.collect(),
		}
	})
	.await;
	Mock::given(method("GET"))
		.and(path_regex(format!("^{route}/[0-9a-f]{{32}}$")))
		.respond_with(move |request: &Request| {
			let runner_id = request
				.url
				.path()
				.rsplit('/')
				.next()
				.and_then(|id| id.parse::<Uuid>().ok())
				.expect("the path ends with a runner ID");

			setup::success(GetRunnerInfoResponse {
				runner: WithId::new(runner_id, runner("a-runner".to_string())),
			})
		})
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path("/version"))
		.respond_with(setup::success(GetVersionResponse {
			version: "0.1.0".parse().expect("valid semver"),
		}))
		.mount(server)
		.await;

	let output = setup::run(setup::state(workspace_id), &["runners"])
		.await
		.expect("listing runners failed");

	assert_eq!(setup::pages_read(server, &route).await, ["0", "1", "2"]);
	assert_eq!(output.json["runners"].as_array().map(Vec::len), Some(45));
	assert!(output.text.contains("runner-44"), "{}", output.text);
}
