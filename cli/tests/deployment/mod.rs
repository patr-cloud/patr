//! Tests for the `patr deployment` commands.

pub mod config_mount;
pub mod create;
pub mod delete;
pub mod history;
pub mod info;
pub mod list;
pub mod logs;
pub mod start;
pub mod stop;
pub mod update;
pub mod wait;

use cli::prelude::*;
use models::api::workspace::{deployment::*, runner::*};
use wiremock::{
	Mock,
	MockServer,
	ResponseTemplate,
	matchers::{method, path},
};

use crate::{
	apply::{
		external_deployment,
		mount_deployment_info,
		mount_deployment_list,
		running_details_with_volume,
	},
	setup,
};

/// The deployment `start` and `stop` act on.
const DEPLOYMENT_NAME: &str = "my-app";
/// The runner [`DEPLOYMENT_NAME`] runs on.
const RUNNER_NAME: &str = "prod-1";

/// The IDs `start` and `stop` tests use.
struct Ids {
	workspace: Uuid,
	deployment: Uuid,
	runner: Uuid,
	machine_type: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: Uuid::parse_str("00000000000000000000000000000001").unwrap(),
			deployment: Uuid::parse_str("00000000000000000000000000000002").unwrap(),
			runner: Uuid::parse_str("00000000000000000000000000000003").unwrap(),
			machine_type: Uuid::parse_str("00000000000000000000000000000004").unwrap(),
		}
	}
}

/// Mount the deployment list `start` and `stop` resolve [`DEPLOYMENT_NAME`]
/// from and the deployment they then read, and answer the runner lookup they
/// make before acting with `runner_info`.
async fn mount_lookups(server: &MockServer, ids: &Ids, runner_info: ResponseTemplate) {
	let deployment = WithId::new(
		ids.deployment,
		external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "1.27"),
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
			"/workspace/{}/runner/{}",
			ids.workspace, ids.runner
		)))
		.respond_with(runner_info)
		.mount(server)
		.await;
}

/// A `GetRunnerInfo` response for [`RUNNER_NAME`], `connected` or not.
fn runner_info(connected: bool) -> ResponseTemplate {
	setup::success(GetRunnerInfoResponse {
		runner: WithId::new(
			Ids::new().runner,
			Runner {
				name: RUNNER_NAME.to_string(),
				connected,
				last_seen: None,
				version: "0.1.0".parse().expect("valid semver"),
			},
		),
	})
}

/// Mount a `GetDeploymentInfo` response with [`DEPLOYMENT_NAME`] in `status`.
/// With `times`, it answers that many requests and then leaves them to the
/// responses mounted after it, which is how a test walks `--wait` through
/// one status after another.
async fn mount_status(
	server: &MockServer,
	ids: &Ids,
	status: DeploymentStatus,
	times: Option<u64>,
) {
	let mock = Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/deployment/{}",
			ids.workspace, ids.deployment
		)))
		.respond_with(setup::success(GetDeploymentInfoResponse {
			deployment: WithId::new(
				ids.deployment,
				Deployment {
					status,
					..external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "1.27")
				},
			),
			running_details: running_details_with_volume(),
		}));

	match times {
		Some(times) => mock.up_to_n_times(times),
		None => mock,
	}
	.mount(server)
	.await;
}

/// How many times the deployment was read.
async fn status_reads(server: &MockServer, ids: &Ids) -> usize {
	setup::requests(server)
		.await
		.iter()
		.filter(|req| {
			req.method.as_str() == "GET" &&
				req.url.path() ==
					format!("/workspace/{}/deployment/{}", ids.workspace, ids.deployment)
		})
		.count()
}
