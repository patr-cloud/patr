//! Tests for the `patr runner` commands.

pub mod current;
pub mod delete;
pub mod deployments;
pub mod info;
pub mod list;
pub mod logs;
pub mod rename;
pub mod setup;
pub mod wait;

use cli::prelude::*;
use models::api::{GetVersionResponse, workspace::runner::*};
use time::OffsetDateTime;
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

/// The runner the tests of the commands on one runner work on.
const RUNNER_NAME: &str = "prod-1";

/// The IDs those tests use.
struct Ids {
	workspace: Uuid,
	runner: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: crate::setup::uuid(1),
			runner: crate::setup::uuid(2),
		}
	}

	/// The path of the workspace's runners in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/runner", self.workspace)
	}

	/// The path of the runner in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.runner)
	}
}

/// [`RUNNER_NAME`], connected and on `version`, or one that has never been.
fn runner(connected: bool, version: &str) -> Runner {
	Runner {
		name: RUNNER_NAME.to_string(),
		connected,
		last_seen: connected.then_some(OffsetDateTime::UNIX_EPOCH),
		version: version.parse().expect("valid semver"),
	}
}

/// Mount `runner`: the list it is looked up in by name, and the runner
/// itself.
async fn mount_runner(server: &MockServer, ids: &Ids, runner: Runner) {
	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(crate::setup::success_list(
			ListRunnersForWorkspaceResponse {
				runners: vec![WithId::new(ids.runner, runner.clone())],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(crate::setup::success(GetRunnerInfoResponse {
			runner: WithId::new(ids.runner, runner),
		}))
		.mount(server)
		.await;
}

/// Mount `GET /version`, which is the version a runner should be on.
async fn mount_api_version(server: &MockServer, version: &str) {
	Mock::given(method("GET"))
		.and(path("/version"))
		.respond_with(crate::setup::success(GetVersionResponse {
			version: version.parse().expect("valid semver"),
		}))
		.mount(server)
		.await;
}
