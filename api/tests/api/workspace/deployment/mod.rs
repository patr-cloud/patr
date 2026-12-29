use std::collections::BTreeMap;

use models::{
	ApiErrorResponseBody,
	ApiSuccessResponseBody,
	api::workspace::deployment::{deploy_history::*, *},
	rbac::WorkspacePermission,
	utils::{Base64String, ListResourceQuery, StringifiedU16, Uuid},
};
use prost::Message;

use crate::prelude::*;

pub mod deploy_history;

/// Fetch the first available deployment machine type for a workspace.
async fn first_machine_type(setup: &TestSetup, workspace_id: Uuid) -> Uuid {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath { workspace_id })
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id
}

/// A minimal valid Patr-registry deployment body (random name, no ports/env,
/// scale 1, not deployed on create). Tests mutate the fields they care about.
fn patr_body(repo: Uuid, runner: Uuid, machine_type: Uuid) -> CreateDeploymentRequest {
	CreateDeploymentRequest {
		name: random_name(8),
		registry: DeploymentRegistry::Internal {
			repository_id: repo,
		},
		image_tag: "latest".to_string(),
		runner,
		machine_type,
		running_details: DeploymentRunningDetails {
			deploy_on_push: false,
			min_horizontal_scale: 1,
			max_horizontal_scale: 1,
			ports: BTreeMap::new(),
			environment_variables: BTreeMap::new(),
			startup_probe: None,
			liveness_probe: None,
			config_mounts: BTreeMap::new(),
			volumes: BTreeMap::new(),
		},
		deploy_on_create: false,
	}
}

/// Send a create-deployment request and return the raw response.
async fn send_create(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	body: CreateDeploymentRequest,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath { workspace_id })
				.headers(CreateDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(body)
				.build(),
		)
		.await
}

/// A full update body seeded from a deployment's current state. Updates now
/// send the whole object, so tests mutate the single field they exercise and
/// leave the rest identical to what the deployment already has.
async fn full_update(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
) -> UpdateDeploymentRequest {
	let info = get_info(setup, token, workspace_id, deployment_id).await;
	UpdateDeploymentRequest {
		name: info.deployment.name.clone(),
		image_tag: info.deployment.image_tag.clone(),
		runner: info.deployment.runner,
		machine_type: info.deployment.machine_type,
		running_details: info.running_details.clone(),
	}
}

/// Send an update-deployment request and return the raw response.
async fn send_update(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
	body: UpdateDeploymentRequest,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateDeploymentRequest>::builder()
				.path(UpdateDeploymentPath {
					workspace_id,
					deployment_id,
				})
				.headers(UpdateDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(body)
				.build(),
		)
		.await
}

/// Fetch a deployment's get-info response.
async fn get_info(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
) -> GetDeploymentInfoResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id,
					deployment_id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>()
		.response
}

/// Send a start-deployment request (with the given `force_restart`).
async fn send_start(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
	force_restart: bool,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<StartDeploymentRequest>::builder()
				.path(StartDeploymentPath {
					workspace_id,
					deployment_id,
				})
				.query(StartDeploymentQuery { force_restart })
				.headers(StartDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// Send a stop-deployment request.
async fn send_stop(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<StopDeploymentRequest>::builder()
				.path(StopDeploymentPath {
					workspace_id,
					deployment_id,
				})
				.headers(StopDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// Send a list-deployments request with the given search, page size and page.
async fn send_list(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	search: DeploymentSearchParams,
	count: usize,
	page: usize,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath { workspace_id })
				.query(ListResourceQuery {
					sort: None,
					search,
					count,
					page,
					additional_query: (),
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// Send a delete-deployment request.
async fn send_delete(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteDeploymentRequest>::builder()
				.path(DeleteDeploymentPath {
					workspace_id,
					deployment_id,
				})
				.headers(DeleteDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

#[tokio::test]
async fn list_machine_types_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>();

	assert!(
		!response.response.machine_types.is_empty(),
		"machine types should not be empty"
	);
}

#[tokio::test]
async fn create_deployment_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	assert!(!deployment.name.is_empty());
}

#[tokio::test]
async fn create_deployment_invalid_name() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	// Get machine type
	let machine_types = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>();

	let mt_id = machine_types.response.machine_types[0].id;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: "!!!".to_string(),
					registry: DeploymentRegistry::External {
						registry: "docker.io".to_string(),
						image_name: "library/nginx".to_string(),
					},
					image_tag: "latest".to_string(),
					runner: runner.id,
					machine_type: mt_id,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports: BTreeMap::new(),
						environment_variables: BTreeMap::new(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for invalid deployment name"
	);
}

#[tokio::test]
async fn list_deployments_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let _deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();

	assert_eq!(1, response.response.deployments.len());
}

#[tokio::test]
async fn list_deployments_empty() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();

	assert!(response.response.deployments.is_empty());
}

#[tokio::test]
async fn get_deployment_info_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>();

	assert_eq!(deployment.name, response.response.deployment.name);
}

#[tokio::test]
async fn get_deployment_info_nonexistent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: Uuid::nil(),
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for nonexistent deployment"
	);
}

#[tokio::test]
async fn update_deployment_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let new_name = random_name(8);
	let mut body = full_update(&setup, &user.access_token, workspace.id, deployment.id).await;
	body.name = new_name.clone();
	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateDeploymentRequest>::builder()
				.path(UpdateDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(UpdateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(body)
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
}

#[tokio::test]
async fn delete_deployment_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteDeploymentRequest>::builder()
				.path(DeleteDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(DeleteDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(DeleteDeploymentResponse));

	// Verify it's gone
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}

#[tokio::test]
async fn start_deployment_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	// Start may succeed or fail depending on runner connectivity — just check
	// it doesn't return 4xx auth error
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<StartDeploymentRequest>::builder()
				.path(StartDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(StartDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(StartDeploymentQuery {
					force_restart: false,
				})
				.build(),
		)
		.await;

	// We accept 200 or 5xx (runner not connected), but NOT 401/403
	let status = response.status_code();
	assert!(
		status.is_success() || status.is_server_error(),
		"expected success or server error (runner not connected), got {status}"
	);
}

#[tokio::test]
async fn stop_deployment_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<StopDeploymentRequest>::builder()
				.path(StopDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(StopDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	let status = response.status_code();
	assert!(
		status.is_success() || status.is_server_error(),
		"expected success or server error, got {status}"
	);
}

#[tokio::test]
async fn get_deployment_logs_works() {
	use api::routes::loki_patr_cloud::models::{EntryAdapter, PushRequest, StreamAdapter};

	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	// Pre-seed Loki with a log line using the same labels Alloy actually pushes:
	// deployment_id, deployment_name, runner_id, workspace_id
	let push_request = PushRequest {
		streams: vec![StreamAdapter {
			labels: format!(
				r#"{{deployment_id="{}", deployment_name="{}", runner_id="{}", workspace_id="{}"}}"#,
				deployment.id, deployment.name, runner.id, workspace.id,
			),
			entries: vec![EntryAdapter {
				timestamp: Some(prost_types::Timestamp {
					seconds: time::OffsetDateTime::now_utc().unix_timestamp(),
					nanos: 0,
				}),
				line: "hello from deployment logs test".to_string(),
			}],
			hash: 0,
		}],
	};
	let encoded = push_request.encode_to_vec();
	let compressed = snap::raw::Encoder::new()
		.compress_vec(&encoded)
		.expect("snappy compress failed");

	let loki_url = format!("{}/loki/api/v1/push", setup.upstream_loki_url());
	let push_resp = reqwest::Client::new()
		.post(&loki_url)
		.header("Content-Type", "application/x-protobuf")
		.header("X-Scope-OrgID", workspace.id.to_string())
		.body(compressed)
		.send()
		.await
		.expect("failed to push to Loki");

	assert!(
		push_resp.status().is_success(),
		"Loki push failed: {}",
		push_resp.text().await.unwrap_or_default()
	);

	// Wait for Loki to index
	tokio::time::sleep(std::time::Duration::from_secs(2)).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentLogsRequest>::builder()
				.path(GetDeploymentLogsPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentLogsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(
		response.status_code(),
		StatusCode::OK,
		"expected 200 from get_deployment_logs"
	);

	let body = response.json::<ApiSuccessResponseBody<GetDeploymentLogsResponse>>();
	assert!(
		!body.response.logs.is_empty(),
		"expected at least one log entry"
	);
	assert!(
		body.response
			.logs
			.iter()
			.any(|l| l.log.contains("hello from deployment logs test")),
		"expected to find the seeded log line"
	);
}

#[tokio::test]
async fn get_deployment_logs_with_search_filter() {
	use api::routes::loki_patr_cloud::models::{EntryAdapter, PushRequest, StreamAdapter};

	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	// Push multiple log lines with the same labels Alloy actually pushes
	let now = time::OffsetDateTime::now_utc().unix_timestamp();
	let push_request = PushRequest {
		streams: vec![StreamAdapter {
			labels: format!(
				r#"{{deployment_id="{}", deployment_name="{}", runner_id="{}", workspace_id="{}"}}"#,
				deployment.id, deployment.name, runner.id, workspace.id,
			),
			entries: vec![
				EntryAdapter {
					timestamp: Some(prost_types::Timestamp {
						seconds: now,
						nanos: 0,
					}),
					line: "normal log message".to_string(),
				},
				EntryAdapter {
					timestamp: Some(prost_types::Timestamp {
						seconds: now + 1,
						nanos: 0,
					}),
					line: "special-keyword-xyzzy in this line".to_string(),
				},
			],
			hash: 0,
		}],
	};
	let encoded = push_request.encode_to_vec();
	let compressed = snap::raw::Encoder::new()
		.compress_vec(&encoded)
		.expect("snappy compress failed");

	let loki_url = format!("{}/loki/api/v1/push", setup.upstream_loki_url());
	reqwest::Client::new()
		.post(&loki_url)
		.header("Content-Type", "application/x-protobuf")
		.header("X-Scope-OrgID", workspace.id.to_string())
		.body(compressed)
		.send()
		.await
		.expect("failed to push to Loki");

	tokio::time::sleep(std::time::Duration::from_secs(2)).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentLogsRequest>::builder()
				.path(GetDeploymentLogsPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.query(GetDeploymentLogsQuery {
					end_time: None,
					limit: None,
					search: Some("special-keyword-xyzzy".to_string()),
				})
				.headers(GetDeploymentLogsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(
		response.status_code(),
		StatusCode::OK,
		"expected 200 from filtered logs query"
	);

	let body = response.json::<ApiSuccessResponseBody<GetDeploymentLogsResponse>>();
	assert!(
		body.response
			.logs
			.iter()
			.all(|l| l.log.contains("special-keyword-xyzzy")),
		"all returned logs should contain the search keyword"
	);
}

/// The search text is matched literally, whatever it contains: a backtick, a
/// double quote or a backslash can't end the LogQL string and add stages to
/// the query.
#[tokio::test]
async fn get_deployment_logs_search_is_literal() {
	use api::routes::loki_patr_cloud::models::{EntryAdapter, PushRequest, StreamAdapter};

	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let now = time::OffsetDateTime::now_utc().unix_timestamp();
	let push_request = PushRequest {
		streams: vec![StreamAdapter {
			labels: format!(
				r#"{{deployment_id="{}", deployment_name="{}", runner_id="{}", workspace_id="{}"}}"#,
				deployment.id, deployment.name, runner.id, workspace.id,
			),
			entries: vec![
				EntryAdapter {
					timestamp: Some(prost_types::Timestamp {
						seconds: now,
						nanos: 0,
					}),
					line: "normal log message".to_string(),
				},
				EntryAdapter {
					timestamp: Some(prost_types::Timestamp {
						seconds: now + 1,
						nanos: 0,
					}),
					line: r#"tick ` quote " slash \ end"#.to_string(),
				},
			],
			hash: 0,
		}],
	};
	let encoded = push_request.encode_to_vec();
	let compressed = snap::raw::Encoder::new()
		.compress_vec(&encoded)
		.expect("snappy compress failed");

	let loki_url = format!("{}/loki/api/v1/push", setup.upstream_loki_url());
	let push_resp = reqwest::Client::new()
		.post(&loki_url)
		.header("Content-Type", "application/x-protobuf")
		.header("X-Scope-OrgID", workspace.id.to_string())
		.body(compressed)
		.send()
		.await
		.expect("failed to push to Loki");

	assert!(
		push_resp.status().is_success(),
		"Loki push failed: {}",
		push_resp.text().await.unwrap_or_default()
	);

	tokio::time::sleep(std::time::Duration::from_secs(2)).await;

	for (search, expected) in [
		(r#"` quote " slash \ end"#, 1),
		("normal log", 1),
		("tick` |= `quote", 0),
		(r#"tick" |= "quote"#, 0),
		(r#"tick\"#, 0),
		("tick\nquote", 0),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<GetDeploymentLogsRequest>::builder()
					.path(GetDeploymentLogsPath {
						workspace_id: workspace.id,
						deployment_id: deployment.id,
					})
					.query(GetDeploymentLogsQuery {
						end_time: None,
						limit: None,
						search: Some(search.to_string()),
					})
					.headers(GetDeploymentLogsRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!(
			response.status_code(),
			StatusCode::OK,
			"expected 200 when searching for {search:?}"
		);

		let logs = response
			.json::<ApiSuccessResponseBody<GetDeploymentLogsResponse>>()
			.response
			.logs;
		assert_eq!(
			expected,
			logs.len(),
			"searching for {search:?} returned {logs:?}"
		);
		assert!(
			logs.iter().all(|l| l.log.contains(search)),
			"searching for {search:?} returned {logs:?}"
		);
	}
}

#[tokio::test]
async fn get_deployment_metric_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentMetricRequest>::builder()
				.path(GetDeploymentMetricPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					metric: DeploymentMetricName::ContainerCpuUsage,
				})
				.headers(GetDeploymentMetricRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(response.status_code(), StatusCode::OK);
}

#[tokio::test]
async fn get_deployment_metric_empty() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentMetricRequest>::builder()
				.path(GetDeploymentMetricPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					metric: DeploymentMetricName::IngressRps,
				})
				.headers(GetDeploymentMetricRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(response.status_code(), StatusCode::OK);
	let body = response.json::<ApiSuccessResponseBody<GetDeploymentMetricResponse>>();
	assert!(
		body.response.data_points.is_empty(),
		"deployment with no seeded metrics should return an empty data_points array"
	);
}

#[tokio::test]
async fn create_deployment_duplicate_name() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mt_id = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: deployment.name.clone(),
					registry: DeploymentRegistry::External {
						registry: "docker.io".to_string(),
						image_name: "library/nginx".to_string(),
					},
					image_tag: "latest".to_string(),
					runner: runner.id,
					machine_type: mt_id,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports: BTreeMap::new(),
						environment_variables: BTreeMap::new(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"creating a deployment with a taken name should fail"
	);
}

/// A create body with the given volume paths.
fn patr_body_with_volumes(
	repo: Uuid,
	runner: Uuid,
	machine_type: Uuid,
	paths: &[&str],
) -> CreateDeploymentRequest {
	let mut body = patr_body(repo, runner, machine_type);
	body.running_details.volumes = paths
		.iter()
		.map(|path| ((*path).to_string(), VolumeConfig {}))
		.collect();
	body
}

#[tokio::test]
async fn create_deployment_with_volumes_round_trips() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let body = patr_body_with_volumes(repo.id, runner.id, mt, &["/data", "/var/lib/postgresql"]);
	let expected = body.running_details.volumes.clone();
	let id = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response
		.id
		.id;

	let info = get_info(&setup, &user.access_token, workspace.id, id).await;
	assert_eq!(info.running_details.volumes, expected);

	// Update is clear-then-reinsert: drop one, keep one.
	let mut update = full_update(&setup, &user.access_token, workspace.id, id).await;
	update.running_details.volumes.remove("/data");
	assert!(
		send_update(&setup, &user.access_token, workspace.id, id, update)
			.await
			.status_code()
			.is_success()
	);
	let info = get_info(&setup, &user.access_token, workspace.id, id).await;
	assert_eq!(
		info.running_details.volumes.keys().collect::<Vec<_>>(),
		["/var/lib/postgresql"]
	);
}

/// The path CHECK on `deployment_volume` is the validation, surfaced as a 400.
#[tokio::test]
async fn create_deployment_with_malformed_volume_path_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	for path in [
		"data",
		"/",
		"/data/",
		"//data",
		"/data//x",
		"/data/./x",
		"/data/../x",
	] {
		let body = patr_body_with_volumes(repo.id, runner.id, mt, &[path]);
		let response = send_create(&setup, &user.access_token, workspace.id, body).await;
		assert_eq!(
			response.json::<ApiErrorResponseBody>().error,
			ErrorType::WrongParameters,
			"{path:?} must be rejected"
		);
	}
}

/// A config mount and a volume at the same path is caught before the DB.
#[tokio::test]
async fn create_deployment_volume_colliding_with_config_mount_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body_with_volumes(repo.id, runner.id, mt, &["/etc/app"]);
	body.running_details
		.config_mounts
		.insert("/etc/app".to_string(), Base64String::from(b"x".to_vec()));
	let response = send_create(&setup, &user.access_token, workspace.id, body).await;
	assert_eq!(
		response.json::<ApiErrorResponseBody>().error,
		ErrorType::WrongParameters
	);
}

/// Volumes are node-local, so more than one replica is refused on create and
/// on update.
#[tokio::test]
async fn deployment_with_volumes_requires_single_replica() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body_with_volumes(repo.id, runner.id, mt, &["/data"]);
	body.running_details.max_horizontal_scale = 2;
	let response = send_create(&setup, &user.access_token, workspace.id, body).await;
	assert_eq!(
		response.json::<ApiErrorResponseBody>().error,
		ErrorType::VolumesRequireSingleReplica
	);

	let body = patr_body_with_volumes(repo.id, runner.id, mt, &["/data"]);
	let id = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response
		.id
		.id;

	let mut update = full_update(&setup, &user.access_token, workspace.id, id).await;
	update.running_details.min_horizontal_scale = 2;
	update.running_details.max_horizontal_scale = 2;
	let response = send_update(&setup, &user.access_token, workspace.id, id, update).await;
	assert_eq!(
		response.json::<ApiErrorResponseBody>().error,
		ErrorType::VolumesRequireSingleReplica
	);
}

#[tokio::test]
async fn create_deployment_with_env_vars() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let mt_id = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id;

	let mut env_vars = BTreeMap::new();
	env_vars.insert(
		"FOO".to_string(),
		EnvironmentVariableValue::String("bar".to_string()),
	);
	env_vars.insert(
		"BAZ".to_string(),
		EnvironmentVariableValue::String("qux".to_string()),
	);

	let create_resp = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: random_name(8),
					registry: DeploymentRegistry::External {
						registry: "docker.io".to_string(),
						image_name: "library/nginx".to_string(),
					},
					image_tag: "latest".to_string(),
					runner: runner.id,
					machine_type: mt_id,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports: BTreeMap::new(),
						environment_variables: env_vars,
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>();

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: create_resp.response.id.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>();

	assert_eq!(
		response
			.response
			.running_details
			.environment_variables
			.len(),
		2
	);
	assert!(
		response
			.response
			.running_details
			.environment_variables
			.contains_key("FOO")
	);
}

#[tokio::test]
async fn create_deployment_with_ports() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let mt_id = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id;

	let mut ports = BTreeMap::new();
	ports.insert(
		models::utils::StringifiedU16::new(8080),
		ExposedPortType::Http,
	);

	let create_resp = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: random_name(8),
					registry: DeploymentRegistry::External {
						registry: "docker.io".to_string(),
						image_name: "library/nginx".to_string(),
					},
					image_tag: "latest".to_string(),
					runner: runner.id,
					machine_type: mt_id,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports,
						environment_variables: BTreeMap::new(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>();

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: create_resp.response.id.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>();

	assert_eq!(response.response.running_details.ports.len(), 1);
}

#[tokio::test]
async fn update_deployment_name_persists() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let new_name = random_name(8);
	let mut body = full_update(&setup, &user.access_token, workspace.id, deployment.id).await;
	body.name = new_name.clone();

	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateDeploymentRequest>::builder()
				.path(UpdateDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(UpdateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(body)
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>();

	assert_eq!(new_name, response.response.deployment.name);
}

#[tokio::test]
async fn update_deployment_machine_type() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let machine_types = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>();

	// Need at least two machine types to switch between.
	let Some(other_mt) = machine_types
		.response
		.machine_types
		.iter()
		.find(|m| m.id != machine_types.response.machine_types[0].id)
	else {
		// Fall back to using the same id — the update should still be a no-op success.
		return;
	};

	let mut body = full_update(&setup, &user.access_token, workspace.id, deployment.id).await;
	body.machine_type = other_mt.id;
	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateDeploymentRequest>::builder()
				.path(UpdateDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(UpdateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(body)
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>();

	assert_eq!(other_mt.id, response.response.deployment.machine_type);
}

#[tokio::test]
async fn start_deployment_idempotent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	for _ in 0..2 {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<StartDeploymentRequest>::builder()
					.path(StartDeploymentPath {
						workspace_id: workspace.id,
						deployment_id: deployment.id,
					})
					.headers(StartDeploymentRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.query(StartDeploymentQuery {
						force_restart: false,
					})
					.build(),
			)
			.await;

		let status = response.status_code();
		assert!(
			status.is_success() || status.is_server_error(),
			"start should be idempotent (no 4xx); got {status}"
		);
	}
}

#[tokio::test]
async fn stop_deployment_idempotent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	for _ in 0..2 {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<StopDeploymentRequest>::builder()
					.path(StopDeploymentPath {
						workspace_id: workspace.id,
						deployment_id: deployment.id,
					})
					.headers(StopDeploymentRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		let status = response.status_code();
		assert!(
			status.is_success() || status.is_server_error(),
			"stop should be idempotent (no 4xx); got {status}"
		);
	}
}

#[tokio::test]
async fn get_deployment_logs_empty() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentLogsRequest>::builder()
				.path(GetDeploymentLogsPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentLogsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(response.status_code(), StatusCode::OK);
	let body = response.json::<ApiSuccessResponseBody<GetDeploymentLogsResponse>>();
	assert!(
		body.response.logs.is_empty(),
		"deployment with no seeded logs should return an empty array"
	);
}

#[tokio::test]
async fn delete_deployment_while_running() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let start_resp = setup
		.make_web_dashboard_call(
			ApiRequest::<StartDeploymentRequest>::builder()
				.path(StartDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(StartDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(StartDeploymentQuery {
					force_restart: false,
				})
				.build(),
		)
		.await;
	let start_status = start_resp.status_code();
	assert!(
		start_status.is_success() || start_status.is_server_error(),
		"start should not return 4xx; got {start_status}"
	);

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteDeploymentRequest>::builder()
				.path(DeleteDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(DeleteDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(DeleteDeploymentResponse));
}

#[tokio::test]
async fn deployment_cross_workspace() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace_a.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace_a.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace_b.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"deployment in workspace A should not be accessible via workspace B's path"
	);
}

#[tokio::test]
async fn deployment_unauthorized() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: BearerToken::from_str("invalid-token").unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}

#[tokio::test]
async fn deployment_wrong_workspace() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let runner = setup
		.create_test_runner(&admin.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&admin.access_token, workspace.id, runner.id)
		.await;

	// Create a second user who is NOT a member of the workspace
	let other_user = setup.create_test_user().await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: other_user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"user without workspace access should be denied"
	);
}

#[tokio::test]
async fn create_patr_deployment_stopped_shape() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details
		.ports
		.insert(StringifiedU16::new(80), ExposedPortType::Http);
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;
	setup.mark_test_runner_online(runner.id).await;

	let info = get_info(&setup, &user.access_token, workspace.id, created.id.id).await;
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped)
	);
	assert!(!info.deployment.should_run);
	assert!(info.deployment.registry.is_internal());
	assert_eq!(info.deployment.registry.repository_id(), Some(repo.id));
	assert_eq!(info.deployment.image_tag, "latest");
	assert!(info.deployment.current_live_digest.is_none());
	assert_eq!(info.running_details.min_horizontal_scale, 1);
	assert_eq!(info.running_details.max_horizontal_scale, 1);
	assert_eq!(
		info.running_details.ports,
		BTreeMap::from([(StringifiedU16::new(80), ExposedPortType::Http)])
	);
}

/// A deployment is created on Patr's own registry or on an external one, and
/// reads back as it was created. Only an external one stores a registry.
#[tokio::test]
async fn create_deployment_registry_types_round_trip() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	for (registry, wire, stored) in [
		(
			DeploymentRegistry::Internal {
				repository_id: repo.id,
			},
			serde_json::json!({
				"registryType": "internal",
				"repositoryId": repo.id,
			}),
			None,
		),
		(
			DeploymentRegistry::External {
				registry: "docker.io".to_string(),
				image_name: "library/nginx".to_string(),
			},
			serde_json::json!({
				"registryType": "external",
				"registry": "docker.io",
				"imageName": "library/nginx",
			}),
			Some("docker.io"),
		),
	] {
		let mut body = patr_body(repo.id, runner.id, mt);
		body.registry = registry.clone();
		let name = body.name.clone();
		let id = send_create(&setup, &user.access_token, workspace.id, body)
			.await
			.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
			.response
			.id
			.id;

		let info = setup
			.make_web_dashboard_call(
				ApiRequest::<GetDeploymentInfoRequest>::builder()
					.path(GetDeploymentInfoPath {
						workspace_id: workspace.id,
						deployment_id: id,
					})
					.headers(GetDeploymentInfoRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		let raw_info = info.json::<serde_json::Value>();
		for key in ["registryType", "repositoryId", "registry", "imageName"] {
			assert_eq!(raw_info.get(key), wire.get(key), "{key} of {registry:?}");
		}
		assert_eq!(
			info.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>()
				.response
				.deployment
				.registry,
			registry
		);

		let listed = send_list(
			&setup,
			&user.access_token,
			workspace.id,
			DeploymentSearchParams {
				name: Some(name),
				..Default::default()
			},
			20,
			0,
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentResponse>>()
		.response
		.deployments;
		assert_eq!(listed.len(), 1);
		assert_eq!(listed[0].id, id);
		assert_eq!(listed[0].registry, registry);

		assert_eq!(
			sqlx::query_scalar::<_, Option<String>>(
				"SELECT registry FROM deployment WHERE id = $1"
			)
			.bind(id)
			.fetch_one(setup.database())
			.await
			.unwrap()
			.as_deref(),
			stored,
			"stored registry of {registry:?}"
		);
	}
}

/// A registry has to say which type it is. One that doesn't is refused,
/// including the shape that marked Patr's own registry with its host.
#[tokio::test]
async fn create_deployment_untyped_registry_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	for registry in [
		serde_json::json!({
			"registry": "registry.patr.cloud",
			"repositoryId": repo.id,
		}),
		serde_json::json!({
			"registry": "docker.io",
			"imageName": "library/nginx",
		}),
	] {
		let body = patr_body(repo.id, runner.id, mt);
		let mut raw_body = serde_json::to_value(&body).unwrap();
		let fields = raw_body.as_object_mut().unwrap();
		fields.remove("registryType");
		fields.remove("repositoryId");
		fields.extend(registry.as_object().unwrap().clone());
		let resp = setup
			.make_web_dashboard_raw_call(
				ApiRequest::<CreateDeploymentRequest>::builder()
					.path(CreateDeploymentPath {
						workspace_id: workspace.id,
					})
					.headers(CreateDeploymentRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.body(body)
					.build(),
				raw_body,
			)
			.await;
		assert_eq!(
			400,
			resp.status_code().as_u16(),
			"a registry without its type should be a bad request: {registry}"
		);
	}
}

/// An external registry without an image name, or Patr's own without a
/// repository, is refused before it reaches the database.
#[tokio::test]
async fn create_deployment_incomplete_registry_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	for registry in [
		serde_json::json!({
			"registryType": "external",
			"registry": "docker.io",
		}),
		serde_json::json!({
			"registryType": "external",
			"imageName": "library/nginx",
		}),
		serde_json::json!({
			"registryType": "external",
			"repositoryId": repo.id,
		}),
		serde_json::json!({
			"registryType": "internal",
		}),
		serde_json::json!({
			"registryType": "internal",
			"registry": "docker.io",
			"imageName": "library/nginx",
		}),
	] {
		let body = patr_body(repo.id, runner.id, mt);
		let mut raw_body = serde_json::to_value(&body).unwrap();
		let fields = raw_body.as_object_mut().unwrap();
		fields.remove("registryType");
		fields.remove("repositoryId");
		fields.extend(registry.as_object().unwrap().clone());
		let resp = setup
			.make_web_dashboard_raw_call(
				ApiRequest::<CreateDeploymentRequest>::builder()
					.path(CreateDeploymentPath {
						workspace_id: workspace.id,
					})
					.headers(CreateDeploymentRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.body(body)
					.build(),
				raw_body,
			)
			.await;
		assert_eq!(
			400,
			resp.status_code().as_u16(),
			"an incomplete registry should be a bad request: {registry}"
		);
	}
}

/// A deployment row has a repository, or a registry and an image name, and
/// never a mix of the two.
#[tokio::test]
async fn deployment_registry_constraint_refuses_mixed_rows() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let internal = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(repo.id, runner.id, mt),
	)
	.await
	.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
	.response
	.id
	.id;
	let external = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await
		.id;

	for (id, set) in [
		(internal, "registry = 'registry.patr.cloud'".to_string()),
		(internal, "registry = 'docker.io'".to_string()),
		(internal, "image_name = 'library/nginx'".to_string()),
		(
			internal,
			"registry = 'docker.io', image_name = 'library/nginx'".to_string(),
		),
		(internal, "repository_id = NULL".to_string()),
		(external, "registry = NULL".to_string()),
		(external, "image_name = NULL".to_string()),
		(external, "registry = NULL, image_name = NULL".to_string()),
		(external, format!("repository_id = '{}'", repo.id)),
		(
			external,
			format!("registry = NULL, repository_id = '{}'", repo.id),
		),
	] {
		let error = sqlx::query(sqlx::AssertSqlSafe(format!(
			"UPDATE deployment SET {set} WHERE id = '{id}'"
		)))
		.execute(setup.database())
		.await
		.expect_err(&format!("`{set}` should be refused"));
		assert_eq!(
			Some("deployment_chk_repository_id_is_valid"),
			error
				.as_database_error()
				.and_then(|error| error.constraint()),
			"{set}"
		);
	}
}

/// An external registry can be any host, the one Patr Cloud serves its own
/// registry on included. The deployment stays external: it has no repository,
/// so a push to the repository its image name spells out redeploys the
/// deployments on that repository and leaves it alone.
#[tokio::test]
async fn external_deployment_on_patr_registry_host_stays_external() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details.deploy_on_push = true;
	body.deploy_on_create = true;
	let internal = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response
		.id
		.id;

	let registry = DeploymentRegistry::External {
		registry: models::utils::constants::CONTAINER_REGISTRY_URL.to_string(),
		image_name: format!("{}/{}", workspace.id, repo.name),
	};
	let mut body = patr_body(repo.id, runner.id, mt);
	body.registry = registry.clone();
	body.running_details.deploy_on_push = true;
	body.deploy_on_create = true;
	let resp = send_create(&setup, &user.access_token, workspace.id, body).await;
	assert_eq!(
		201,
		resp.status_code().as_u16(),
		"an external registry on Patr's own host should be accepted"
	);
	let external = resp
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response
		.id
		.id;

	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "latest")
		.await;

	let info = get_info(&setup, &user.access_token, workspace.id, external).await;
	assert_eq!(info.deployment.registry, registry);
	assert_eq!(info.deployment.current_live_digest, None);
	assert_eq!(
		get_info(&setup, &user.access_token, workspace.id, internal)
			.await
			.deployment
			.current_live_digest,
		Some(image.manifest_digest)
	);
}

#[tokio::test]
async fn deploy_on_create_sets_deploying() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.deploy_on_create = true;
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;
	setup.mark_test_runner_online(runner.id).await;

	let info = get_info(&setup, &user.access_token, workspace.id, created.id.id).await;
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying)
	);
	assert!(info.deployment.should_run);
}

#[tokio::test]
async fn create_deployment_image_tag_keeps_case() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.image_tag = "Latest-V2".to_string();
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;

	let info = get_info(&setup, &user.access_token, workspace.id, created.id.id).await;
	assert_eq!(info.deployment.image_tag, "Latest-V2");
}

#[tokio::test]
async fn create_deployment_reusable_after_delete() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;
	let name = random_name(8);

	let mut body = patr_body(repo.id, runner.id, mt);
	body.name = name.clone();
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;

	let mut dup = patr_body(repo.id, runner.id, mt);
	dup.name = name.clone();
	let dup_resp = send_create(&setup, &user.access_token, workspace.id, dup).await;
	assert_eq!(
		409,
		dup_resp.status_code().as_u16(),
		"duplicate deployment name should be 409"
	);

	send_delete(&setup, &user.access_token, workspace.id, created.id.id)
		.await
		.assert_json(&ApiSuccessResponseBody::new(DeleteDeploymentResponse));

	let mut readd = patr_body(repo.id, runner.id, mt);
	readd.name = name;
	let readd_resp = send_create(&setup, &user.access_token, workspace.id, readd).await;
	assert!(
		readd_resp.status_code().is_success(),
		"name should be reusable after delete, got {}",
		readd_resp.status_code()
	);
}

/// HTTP is the only port type, so a TCP port is rejected as a bad request
/// instead of reaching the database.
#[tokio::test]
async fn create_deployment_tcp_port_rejected() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let body = patr_body(repo.id, runner.id, mt);
	let mut raw_body = serde_json::to_value(&body).unwrap();
	raw_body["ports"] = serde_json::json!({ "5432": "tcp" });
	let resp = setup
		.make_web_dashboard_raw_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(body)
				.build(),
			raw_body,
		)
		.await;
	assert_eq!(
		400,
		resp.status_code().as_u16(),
		"a TCP port should be rejected as a bad request"
	);
}

#[tokio::test]
async fn create_deployment_startup_probe_roundtrip() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details
		.ports
		.insert(StringifiedU16::new(8080), ExposedPortType::Http);
	body.running_details.startup_probe = Some(DeploymentProbe {
		port: 8080,
		path: "/healthz".to_string(),
	});
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;

	let info = get_info(&setup, &user.access_token, workspace.id, created.id.id).await;
	assert_eq!(
		info.running_details.startup_probe,
		Some(DeploymentProbe {
			port: 8080,
			path: "/healthz".to_string(),
		})
	);
}

#[tokio::test]
async fn create_deployment_config_mount_roundtrip() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details.config_mounts.insert(
		"/etc/app/conf".to_string(),
		Base64String::from(b"hello config\n".to_vec()),
	);
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;

	let info = get_info(&setup, &user.access_token, workspace.id, created.id.id).await;
	let mount = info
		.running_details
		.config_mounts
		.get("/etc/app/conf")
		.expect("config mount should round-trip");
	assert_eq!(&mount[..], b"hello config\n");
}

// ---------- create: name / fk / scale validation ----------

#[tokio::test]
async fn create_deployment_name_length_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	for (name, expect_ok) in [
		("a".to_string(), false),
		("ab".to_string(), true),
		("a".repeat(255), true),
		("a".repeat(256), false),
	] {
		let mut body = patr_body(repo.id, runner.id, mt);
		body.name = name.clone();
		let resp = send_create(&setup, &user.access_token, workspace.id, body).await;
		if expect_ok {
			assert!(
				resp.status_code().is_success(),
				"name len {} should be accepted, got {}",
				name.len(),
				resp.status_code()
			);
		} else {
			assert_eq!(
				400,
				resp.status_code().as_u16(),
				"name len {} should be rejected with 400",
				name.len()
			);
		}
	}
}

#[tokio::test]
async fn create_deployment_name_charset() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut bad = patr_body(repo.id, runner.id, mt);
	bad.name = "a/b/c".to_string();
	assert_eq!(
		400,
		send_create(&setup, &user.access_token, workspace.id, bad)
			.await
			.status_code()
			.as_u16(),
		"a slash in the name should be rejected"
	);

	let mut ok = patr_body(repo.id, runner.id, mt);
	ok.name = "My App-1_v.2".to_string();
	assert!(
		send_create(&setup, &user.access_token, workspace.id, ok)
			.await
			.status_code()
			.is_success(),
		"allowed punctuation should be accepted"
	);
}

#[tokio::test]
async fn create_deployment_name_trimmed() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;
	let name = random_name(8);

	let mut body = patr_body(repo.id, runner.id, mt);
	body.name = format!("  {name}  ");
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;

	let info = get_info(&setup, &user.access_token, workspace.id, created.id.id).await;
	assert_eq!(info.deployment.name, name, "name should be trimmed");
}

#[tokio::test]
async fn create_deployment_nonexistent_repo_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let resp = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(Uuid::nil(), runner.id, mt),
	)
	.await;
	assert!(
		resp.status_code().is_server_error(),
		"a nonexistent repository should fail the FK → 500, got {}",
		resp.status_code()
	);
}

#[tokio::test]
async fn create_deployment_cross_workspace_repo_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let other = setup.create_test_user().await;
	let other_ws = setup.create_test_workspace(&other.access_token).await;
	let other_repo = setup
		.create_test_container_repo(&other.access_token, other_ws.id)
		.await;

	let resp = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(other_repo.id, runner.id, mt),
	)
	.await;
	assert!(
		resp.status_code().is_server_error(),
		"a cross-workspace repository should fail the workspace-scoped FK → 500, got {}",
		resp.status_code()
	);
}

/// A runner that doesn't exist is refused the same way as one in another
/// workspace, so the response doesn't tell the two apart.
#[tokio::test]
async fn create_deployment_nonexistent_runner_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let resp = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(repo.id, Uuid::nil(), mt),
	)
	.await;
	assert_eq!(
		resp.status_code(),
		StatusCode::BAD_REQUEST,
		"a nonexistent runner must be refused like one in another workspace"
	);
}

#[tokio::test]
async fn update_deployment_nonexistent_runner_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.runner = Uuid::nil();
	let resp = send_update(&setup, &user.access_token, workspace.id, dep.id, body).await;
	assert_eq!(
		resp.status_code(),
		StatusCode::BAD_REQUEST,
		"moving a deployment to a nonexistent runner must be refused like one in another workspace"
	);
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.deployment.runner, runner.id,
		"a refused move must leave the deployment where it was"
	);
}

#[tokio::test]
async fn create_deployment_cross_workspace_runner_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let other = setup.create_test_user().await;
	let other_ws = setup.create_test_workspace(&other.access_token).await;
	let other_runner = setup
		.create_test_runner(&other.access_token, other_ws.id)
		.await;

	let resp = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(repo.id, other_runner.id, mt),
	)
	.await;
	assert_eq!(
		resp.status_code(),
		StatusCode::BAD_REQUEST,
		"a runner from another workspace must be refused"
	);
}

#[tokio::test]
async fn update_deployment_cross_workspace_runner_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let other = setup.create_test_user().await;
	let other_ws = setup.create_test_workspace(&other.access_token).await;
	let other_runner = setup
		.create_test_runner(&other.access_token, other_ws.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.runner = other_runner.id;
	let resp = send_update(&setup, &user.access_token, workspace.id, dep.id, body).await;
	assert_eq!(
		resp.status_code(),
		StatusCode::BAD_REQUEST,
		"moving a deployment to a runner in another workspace must be refused"
	);
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.deployment.runner, runner.id,
		"a refused move must leave the deployment where it was"
	);
}

#[tokio::test]
async fn create_deployment_nonexistent_machine_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let resp = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(repo.id, runner.id, Uuid::nil()),
	)
	.await;
	assert!(
		resp.status_code().is_server_error(),
		"a nonexistent machine type should fail the FK → 500, got {}",
		resp.status_code()
	);
}

#[tokio::test]
async fn create_deployment_min_scale_zero_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	// Both create and update reject minHorizontalScale=0 — a deployment can't
	// run zero replicas.
	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details.min_horizontal_scale = 0;
	assert!(
		send_create(&setup, &user.access_token, workspace.id, body)
			.await
			.status_code()
			.is_client_error(),
		"create should reject minHorizontalScale=0"
	);
}

#[tokio::test]
async fn create_deployment_max_less_than_min_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details.min_horizontal_scale = 5;
	body.running_details.max_horizontal_scale = 2;
	assert!(
		send_create(&setup, &user.access_token, workspace.id, body)
			.await
			.status_code()
			.is_server_error(),
		"max < min should hit the DB CHECK → 500"
	);
}

#[tokio::test]
async fn create_deployment_unexposed_probe_port_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details
		.ports
		.insert(StringifiedU16::new(80), ExposedPortType::Http);
	body.running_details.startup_probe = Some(DeploymentProbe {
		port: 9999,
		path: "/healthz".to_string(),
	});
	assert!(
		send_create(&setup, &user.access_token, workspace.id, body)
			.await
			.status_code()
			.is_server_error(),
		"a startup-probe port that isn't exposed should fail the FK → 500"
	);
}

// ---------- list: ordering / pagination / bounds ----------

#[tokio::test]
async fn list_deployments_ordered_created_desc() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let mut names = Vec::new();
	for _ in 0..3 {
		names.push(
			setup
				.create_test_deployment(&user.access_token, workspace.id, runner.id)
				.await
				.name,
		);
	}

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					count: 100,
					page: 0,
					additional_query: (),
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();

	let listed: Vec<String> = response
		.response
		.deployments
		.iter()
		.map(|d| d.name.clone())
		.collect();
	names.reverse();
	assert_eq!(names, listed, "deployments should be ordered created DESC");
}

#[tokio::test]
async fn list_deployments_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	for _ in 0..5 {
		setup
			.create_test_deployment(&user.access_token, workspace.id, runner.id)
			.await;
	}

	let mut pages = Vec::new();
	for page in 0..2usize {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListDeploymentRequest>::builder()
					.path(ListDeploymentPath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListDeploymentRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		assert_eq!("5", response.header("x-total-count"));
		pages.push(response.json::<ApiSuccessResponseBody<ListDeploymentResponse>>());
	}
	assert_eq!(2, pages[0].response.deployments.len());
	assert_eq!(2, pages[1].response.deployments.len());
	let ids: std::collections::BTreeSet<Uuid> = pages[0]
		.response
		.deployments
		.iter()
		.chain(pages[1].response.deployments.iter())
		.map(|d| d.id)
		.collect();
	assert_eq!(4, ids.len(), "the two pages should not overlap");
}

#[tokio::test]
async fn list_deployments_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					count: 10,
					page: 50,
					additional_query: (),
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(
		400,
		response.status_code().as_u16(),
		"a page past the end should be PageOutOfBounds (400)"
	);
}

/// The total count only covers the deployments that match the search.
#[tokio::test]
async fn list_deployments_search_counts_only_matches() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment1 = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: DeploymentSearchParams {
						name: Some(deployment1.name.clone()),
						..Default::default()
					},
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!("1", response.header("x-total-count"));
	let body = response.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();
	assert_eq!(1, body.response.deployments.len());
	assert_eq!(deployment1.id, body.response.deployments[0].id);
}

#[tokio::test]
async fn list_deployments_page_zero_empty_allowed() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();
	assert!(
		response.response.deployments.is_empty(),
		"page 0 of an empty result set is a legitimately empty list"
	);
}

/// The status filter, the total count and paging all run on the derived
/// status, not on what the runner last reported.
#[tokio::test]
async fn list_deployments_filters_by_derived_status() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;
	let offline_runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let mut ids = BTreeMap::new();
	for (runner_id, should_run, observed_status) in [
		(runner.id, true, "running"),
		(runner.id, false, "running"),
		(runner.id, false, "running"),
		(runner.id, false, "stopped"),
		(offline_runner.id, true, "running"),
	] {
		let dep = setup
			.create_test_deployment(&user.access_token, workspace.id, runner_id)
			.await;
		setup
			.execute_sql(&format!(
				"UPDATE deployment SET should_run = {should_run}, observed_status = '{observed_status}' WHERE id = '{}'",
				dep.id
			))
			.await;
		ids.entry((runner_id, should_run, observed_status))
			.or_insert_with(Vec::new)
			.push(dep.id);
	}

	// `running` is observed on four of them, but only one is derived as running.
	let response = send_list(
		&setup,
		&user.access_token,
		workspace.id,
		DeploymentSearchParams {
			status: Some(vec![DeploymentStatus::Observed(
				ObservedDeploymentStatus::Running,
			)]),
			..Default::default()
		},
		10,
		0,
	)
	.await;
	assert_eq!("1", response.header("x-total-count"));
	let body = response.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();
	assert_eq!(
		vec![ids[&(runner.id, true, "running")][0]],
		body.response
			.deployments
			.iter()
			.map(|deployment| deployment.id)
			.collect::<Vec<_>>()
	);
	assert_eq!(
		body.response.deployments[0].status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running)
	);

	let unreachable = send_list(
		&setup,
		&user.access_token,
		workspace.id,
		DeploymentSearchParams {
			status: Some(vec![DeploymentStatus::Unreachable]),
			..Default::default()
		},
		10,
		0,
	)
	.await
	.json::<ApiSuccessResponseBody<ListDeploymentResponse>>();
	assert_eq!(
		vec![ids[&(offline_runner.id, true, "running")][0]],
		unreachable
			.response
			.deployments
			.iter()
			.map(|deployment| deployment.id)
			.collect::<Vec<_>>()
	);

	// Three match `stopping` or `stopped`; page through them two at a time.
	let search = DeploymentSearchParams {
		status: Some(vec![
			DeploymentStatus::Stopping,
			DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped),
		]),
		..Default::default()
	};
	let mut listed = Vec::new();
	for page in 0..2 {
		let response = send_list(
			&setup,
			&user.access_token,
			workspace.id,
			search.clone(),
			2,
			page,
		)
		.await;
		assert_eq!("3", response.header("x-total-count"));
		listed.extend(
			response
				.json::<ApiSuccessResponseBody<ListDeploymentResponse>>()
				.response
				.deployments
				.into_iter()
				.map(|deployment| deployment.id),
		);
	}
	let mut expected = ids[&(runner.id, false, "running")].clone();
	expected.extend(&ids[&(runner.id, false, "stopped")]);
	listed.sort();
	expected.sort();
	assert_eq!(expected, listed);

	let out_of_bounds = send_list(&setup, &user.access_token, workspace.id, search, 2, 2).await;
	assert_eq!(
		400,
		out_of_bounds.status_code().as_u16(),
		"a page past the filtered results should be PageOutOfBounds (400)"
	);
}

/// A status this build doesn't know parses as `unknown`, which no deployment
/// ever has, so it matches nothing rather than failing the query.
#[tokio::test]
async fn list_deployments_unknown_status_matches_nothing() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let response = send_list(
		&setup,
		&user.access_token,
		workspace.id,
		DeploymentSearchParams {
			status: Some(vec![DeploymentStatus::Observed(
				ObservedDeploymentStatus::Unknown,
			)]),
			..Default::default()
		},
		10,
		0,
	)
	.await;
	assert_eq!(StatusCode::OK, response.status_code());
	assert_eq!("0", response.header("x-total-count"));
}

// ---------- lifecycle ----------

#[tokio::test]
async fn start_deployment_sets_deploying() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;

	send_start(&setup, &user.access_token, workspace.id, dep.id, false).await;
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert!(info.deployment.should_run);
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying)
	);
}

#[tokio::test]
async fn stop_deployment_sets_stopped() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;
	setup
		.execute_sql(&format!(
			"UPDATE deployment SET should_run = TRUE WHERE id = '{}'",
			dep.id
		))
		.await;

	send_stop(&setup, &user.access_token, workspace.id, dep.id).await;
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert!(!info.deployment.should_run);
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped)
	);
}

#[tokio::test]
async fn start_deployment_force_restart_is_noop() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;

	// force_restart is destructured but ignored — start still sets Deploying.
	send_start(&setup, &user.access_token, workspace.id, dep.id, true).await;
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying)
	);
}

#[tokio::test]
async fn start_running_deployment_keeps_running() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;
	setup
		.execute_sql(&format!(
			"UPDATE deployment SET should_run = TRUE, observed_status = 'running' WHERE id = '{}'",
			dep.id
		))
		.await;

	// Start only sets the intent, so what the runner last saw still shows.
	send_start(&setup, &user.access_token, workspace.id, dep.id, false).await;
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running)
	);
}

#[tokio::test]
async fn stop_running_deployment_sets_stopping() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;
	setup
		.execute_sql(&format!(
			"UPDATE deployment SET should_run = TRUE, observed_status = 'running' WHERE id = '{}'",
			dep.id
		))
		.await;

	// Stopping until the runner reports the deployment stopped.
	send_stop(&setup, &user.access_token, workspace.id, dep.id).await;
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(info.deployment.status, DeploymentStatus::Stopping);
}

#[tokio::test]
async fn repeat_delete_deployment_401() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	send_delete(&setup, &user.access_token, workspace.id, dep.id)
		.await
		.assert_json(&ApiSuccessResponseBody::new(DeleteDeploymentResponse));
	let second = send_delete(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		401,
		second.status_code().as_u16(),
		"repeat delete should 401 (anti-enumeration)"
	);
}

#[tokio::test]
async fn delete_deployment_from_each_state() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	for state in [
		"deploying",
		"running",
		"crashing",
		"health_check_failing",
		"image_pull_failed",
		"invalid_architecture",
		"errored",
		"stopped",
	] {
		let dep = setup
			.create_test_deployment(&user.access_token, workspace.id, runner.id)
			.await;
		setup
			.execute_sql(&format!(
				"UPDATE deployment SET observed_status = '{state}' WHERE id = '{}'",
				dep.id
			))
			.await;
		send_delete(&setup, &user.access_token, workspace.id, dep.id)
			.await
			.assert_json(&ApiSuccessResponseBody::new(DeleteDeploymentResponse));
	}
}

/// Every combination of runner liveness, intent and observed status maps to
/// one public status.
#[tokio::test]
async fn get_info_derives_status() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let online_runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	setup.mark_test_runner_online(online_runner.id).await;
	let never_connected_runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	// Connected, but not seen for an hour: what an API crash leaves behind.
	let stale_runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	setup
		.execute_sql(&format!(
			"UPDATE runner SET is_connected = TRUE, last_seen = NOW() - INTERVAL '1 hour' WHERE id = '{}'",
			stale_runner.id
		))
		.await;

	let cases = [
		(
			never_connected_runner.id,
			true,
			None,
			DeploymentStatus::Unreachable,
		),
		(
			never_connected_runner.id,
			false,
			Some("running"),
			DeploymentStatus::Unreachable,
		),
		(
			stale_runner.id,
			true,
			Some("running"),
			DeploymentStatus::Unreachable,
		),
		(stale_runner.id, false, None, DeploymentStatus::Unreachable),
		(
			online_runner.id,
			false,
			None,
			DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped),
		),
		(
			online_runner.id,
			false,
			Some("stopped"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped),
		),
		(
			online_runner.id,
			false,
			Some("running"),
			DeploymentStatus::Stopping,
		),
		(
			online_runner.id,
			false,
			Some("crashing"),
			DeploymentStatus::Stopping,
		),
		(
			online_runner.id,
			true,
			None,
			DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		),
		(
			online_runner.id,
			true,
			Some("stopped"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		),
		(
			online_runner.id,
			true,
			Some("deploying"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		),
		(
			online_runner.id,
			true,
			Some("running"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		),
		(
			online_runner.id,
			true,
			Some("crashing"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::Crashing),
		),
		(
			online_runner.id,
			true,
			Some("health_check_failing"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::HealthCheckFailing),
		),
		(
			online_runner.id,
			true,
			Some("image_pull_failed"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::ImagePullFailed),
		),
		(
			online_runner.id,
			true,
			Some("invalid_architecture"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::InvalidArchitecture),
		),
		(
			online_runner.id,
			true,
			Some("errored"),
			DeploymentStatus::Observed(ObservedDeploymentStatus::Errored),
		),
	];
	for (runner_id, should_run, observed_status, expected) in cases {
		let dep = setup
			.create_test_deployment(&user.access_token, workspace.id, runner_id)
			.await;
		setup
			.execute_sql(&format!(
				"UPDATE deployment SET should_run = {should_run}, observed_status = {} WHERE id = '{}'",
				observed_status.map_or_else(|| "NULL".to_string(), |status| format!("'{status}'")),
				dep.id
			))
			.await;

		let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
		assert_eq!(
			info.deployment.status, expected,
			"should_run {should_run}, observed {observed_status:?} on runner {runner_id}"
		);
		assert_eq!(info.deployment.should_run, should_run);
	}
}

#[tokio::test]
async fn start_stop_nonexistent_deployment_401() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	assert_eq!(
		401,
		send_start(&setup, &user.access_token, workspace.id, Uuid::nil(), false)
			.await
			.status_code()
			.as_u16()
	);
	assert_eq!(
		401,
		send_stop(&setup, &user.access_token, workspace.id, Uuid::nil())
			.await
			.status_code()
			.as_u16()
	);
}

// ---------- update ----------

#[tokio::test]
async fn update_deployment_invalid_name_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.name = "a/b".to_string();
	assert_eq!(
		400,
		send_update(&setup, &user.access_token, workspace.id, dep.id, body)
			.await
			.status_code()
			.as_u16()
	);
}

#[tokio::test]
async fn update_deployment_image_tag_persists() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, deployment.id).await;
	body.image_tag = "alpine".to_string();
	assert_eq!(
		202,
		send_update(
			&setup,
			&user.access_token,
			workspace.id,
			deployment.id,
			body
		)
		.await
		.status_code()
		.as_u16()
	);

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetDeploymentInfoResponse>>();

	assert_eq!("alpine", response.response.deployment.image_tag);
}

#[tokio::test]
async fn update_deployment_invalid_tag_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.image_tag = "bad tag!".to_string();
	assert_eq!(
		400,
		send_update(&setup, &user.access_token, workspace.id, dep.id, body)
			.await
			.status_code()
			.as_u16()
	);
}

#[tokio::test]
async fn update_deployment_empty_tag_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.image_tag = "   ".to_string();
	assert_eq!(
		400,
		send_update(&setup, &user.access_token, workspace.id, dep.id, body)
			.await
			.status_code()
			.as_u16()
	);
}

#[tokio::test]
async fn update_deployment_change_runner() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let runner2 = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.runner = runner2.id;
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(info.deployment.runner, runner2.id);
}

/// What the old runner last saw says nothing about the new one, so a move
/// clears it. Any other update keeps it.
#[tokio::test]
async fn update_deployment_change_runner_resets_observed_status() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let runner2 = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	setup.mark_test_runner_online(runner.id).await;
	setup.mark_test_runner_online(runner2.id).await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	setup
		.execute_sql(&format!(
			"UPDATE deployment SET should_run = TRUE, observed_status = 'running' WHERE id = '{}'",
			dep.id
		))
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.name = random_name(8);
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running)
	);

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.runner = runner2.id;
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.deployment.status,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying)
	);
	assert!(info.deployment.should_run);
}

/// The ingress KV entry carries the deployment's intent from the database, and
/// no status.
#[tokio::test]
async fn deployment_kv_carries_should_run() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let key = dep.id.to_string();

	let kv = setup.last_cloudflare_kv_write(&key).await.unwrap();
	assert_eq!(kv["shouldRun"], false);
	assert!(kv.get("status").is_none());

	// An update leaves the intent alone, so a stopped deployment stays stopped.
	let body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	let kv = setup.last_cloudflare_kv_write(&key).await.unwrap();
	assert_eq!(kv["shouldRun"], false);

	send_start(&setup, &user.access_token, workspace.id, dep.id, false).await;
	let kv = setup.last_cloudflare_kv_write(&key).await.unwrap();
	assert_eq!(kv["shouldRun"], true);

	let body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	let kv = setup.last_cloudflare_kv_write(&key).await.unwrap();
	assert_eq!(kv["shouldRun"], true);

	send_stop(&setup, &user.access_token, workspace.id, dep.id).await;
	let kv = setup.last_cloudflare_kv_write(&key).await.unwrap();
	assert_eq!(kv["shouldRun"], false);
}

/// A push redeploys every deployment on the tag that should be running,
/// whatever the runner last saw, and leaves stopped ones alone.
#[tokio::test]
async fn deploy_on_push_redeploys_deployments_that_should_run() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let mut deployments = Vec::new();
	for (should_run, observed_status) in [(true, "errored"), (true, "crashing"), (false, "stopped")]
	{
		let mut body = patr_body(repo.id, runner.id, mt);
		body.running_details.deploy_on_push = true;
		let id = send_create(&setup, &user.access_token, workspace.id, body)
			.await
			.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
			.response
			.id
			.id;
		setup
			.execute_sql(&format!(
				"UPDATE deployment SET should_run = {should_run}, observed_status = '{observed_status}' WHERE id = '{id}'"
			))
			.await;
		deployments.push((id, should_run, observed_status));
	}

	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "latest")
		.await;

	for (id, should_run, observed_status) in deployments {
		let info = get_info(&setup, &user.access_token, workspace.id, id).await;
		assert_eq!(
			info.deployment.current_live_digest.as_deref() == Some(image.manifest_digest.as_str()),
			should_run,
			"should_run {should_run}, observed {observed_status}"
		);
	}
}

#[tokio::test]
async fn update_deployment_deploy_on_push() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.running_details.deploy_on_push = true;
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert!(info.running_details.deploy_on_push);
}

#[tokio::test]
async fn update_deployment_min_scale_zero_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	// Update enforces minHorizontalScale >= 1, same as create.
	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.running_details.min_horizontal_scale = 0;
	assert!(
		send_update(&setup, &user.access_token, workspace.id, dep.id, body)
			.await
			.status_code()
			.is_client_error(),
		"update should reject minHorizontalScale=0"
	);
}

#[tokio::test]
async fn update_deployment_max_less_than_min_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.running_details.min_horizontal_scale = 5;
	body.running_details.max_horizontal_scale = 2;
	assert!(
		send_update(&setup, &user.access_token, workspace.id, dep.id, body)
			.await
			.status_code()
			.is_server_error(),
		"max < min on update should hit the DB CHECK → 500"
	);
}

#[tokio::test]
async fn update_deployment_ports_replaced() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut first = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	first.running_details.ports =
		BTreeMap::from([(StringifiedU16::new(80), ExposedPortType::Http)]);
	send_update(&setup, &user.access_token, workspace.id, dep.id, first)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let mut second = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	second.running_details.ports = BTreeMap::from([
		(StringifiedU16::new(8080), ExposedPortType::Http),
		(StringifiedU16::new(9090), ExposedPortType::Http),
	]);
	send_update(&setup, &user.access_token, workspace.id, dep.id, second)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.running_details.ports,
		BTreeMap::from([
			(StringifiedU16::new(8080), ExposedPortType::Http),
			(StringifiedU16::new(9090), ExposedPortType::Http),
		]),
		"ports should be replaced wholesale when provided"
	);
}

#[tokio::test]
async fn update_deployment_ports_omitted_kept() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut set_ports = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	set_ports.running_details.ports = BTreeMap::from([
		(StringifiedU16::new(80), ExposedPortType::Http),
		(StringifiedU16::new(8080), ExposedPortType::Http),
	]);
	send_update(&setup, &user.access_token, workspace.id, dep.id, set_ports)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let mut name_only = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	name_only.name = random_name(8);
	send_update(&setup, &user.access_token, workspace.id, dep.id, name_only)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.running_details.ports,
		BTreeMap::from([
			(StringifiedU16::new(80), ExposedPortType::Http),
			(StringifiedU16::new(8080), ExposedPortType::Http),
		]),
		"omitting ports should keep the existing ones"
	);
}

#[tokio::test]
async fn update_deployment_env_replaced_and_kept() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut set_env = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	set_env.running_details.environment_variables = BTreeMap::from([
		(
			"B".to_string(),
			EnvironmentVariableValue::String("2".to_string()),
		),
		(
			"C".to_string(),
			EnvironmentVariableValue::String("3".to_string()),
		),
	]);
	send_update(&setup, &user.access_token, workspace.id, dep.id, set_env)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(info.running_details.environment_variables.len(), 2);

	let mut name_only = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	name_only.name = random_name(8);
	send_update(&setup, &user.access_token, workspace.id, dep.id, name_only)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let info = get_info(&setup, &user.access_token, workspace.id, dep.id).await;
	assert_eq!(
		info.running_details.environment_variables.len(),
		2,
		"omitting env should keep the existing vars"
	);
}

#[tokio::test]
async fn update_deployment_startup_probe_set_then_cleared() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	// Need an exposed port for the probe FK.
	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details
		.ports
		.insert(StringifiedU16::new(8080), ExposedPortType::Http);
	let created = send_create(&setup, &user.access_token, workspace.id, body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response;
	let dep_id = created.id.id;

	let mut set_probe = full_update(&setup, &user.access_token, workspace.id, dep_id).await;
	set_probe.running_details.startup_probe = Some(DeploymentProbe {
		port: 8080,
		path: "/healthz".to_string(),
	});
	send_update(&setup, &user.access_token, workspace.id, dep_id, set_probe)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	assert_eq!(
		get_info(&setup, &user.access_token, workspace.id, dep_id)
			.await
			.running_details
			.startup_probe,
		Some(DeploymentProbe {
			port: 8080,
			path: "/healthz".to_string(),
		})
	);

	// Clearing a probe now means sending `None` (the port=0 sentinel is gone).
	let mut clear_probe = full_update(&setup, &user.access_token, workspace.id, dep_id).await;
	clear_probe.running_details.startup_probe = None;
	send_update(
		&setup,
		&user.access_token,
		workspace.id,
		dep_id,
		clear_probe,
	)
	.await
	.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));
	assert!(
		get_info(&setup, &user.access_token, workspace.id, dep_id)
			.await
			.running_details
			.startup_probe
			.is_none(),
		"sending startup_probe: None should clear the startup probe"
	);
}

#[tokio::test]
async fn update_deployment_nonexistent_401() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let body = UpdateDeploymentRequest {
		name: "x-y-z".to_string(),
		image_tag: "latest".to_string(),
		runner: Uuid::nil(),
		machine_type: Uuid::nil(),
		running_details: DeploymentRunningDetails {
			deploy_on_push: false,
			min_horizontal_scale: 1,
			max_horizontal_scale: 1,
			ports: BTreeMap::new(),
			environment_variables: BTreeMap::new(),
			startup_probe: None,
			liveness_probe: None,
			config_mounts: BTreeMap::new(),
			volumes: BTreeMap::new(),
		},
	};
	assert_eq!(
		401,
		send_update(&setup, &user.access_token, workspace.id, Uuid::nil(), body)
			.await
			.status_code()
			.as_u16()
	);
}

#[tokio::test]
async fn update_deployment_writes_no_deploy_history() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let dep = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, dep.id).await;
	body.name = random_name(8);
	send_update(&setup, &user.access_token, workspace.id, dep.id, body)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateDeploymentResponse));

	let history = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: dep.id,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>();
	assert!(
		history.response.deploys.is_empty(),
		"update should not write a deploy-history row"
	);
}

// ---------- create / update: env vars the runner couldn't apply ----------

/// Keys and values the runner would refuse or mangle in `KEY=value`: blank or
/// `=`-bearing keys, whitespace in keys, NUL anywhere, and blank values.
fn invalid_env_vars() -> Vec<(String, EnvironmentVariableValue)> {
	[
		("", "value"),
		("A=B", "value"),
		("A B", "value"),
		("A\0B", "value"),
		("KEY", ""),
		("KEY", "   "),
		("KEY", "a\0b"),
	]
	.into_iter()
	.map(|(key, value)| {
		(
			key.to_string(),
			EnvironmentVariableValue::String(value.to_string()),
		)
	})
	.collect()
}

#[tokio::test]
async fn create_deployment_rejects_invalid_env_vars() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	for (key, value) in invalid_env_vars() {
		let mut body = patr_body(repo.id, runner.id, mt);
		body.running_details
			.environment_variables
			.insert(key.clone(), value.clone());

		let response = send_create(&setup, &user.access_token, workspace.id, body).await;
		assert_eq!(
			response.status_code(),
			StatusCode::BAD_REQUEST,
			"env var {key:?}={value:?} must be rejected"
		);
	}
}

#[tokio::test]
async fn update_deployment_rejects_invalid_env_vars() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;
	let deployment = send_create(
		&setup,
		&user.access_token,
		workspace.id,
		patr_body(repo.id, runner.id, mt),
	)
	.await
	.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
	.response
	.id
	.id;

	for (key, value) in invalid_env_vars() {
		let mut body = full_update(&setup, &user.access_token, workspace.id, deployment).await;
		body.running_details
			.environment_variables
			.insert(key.clone(), value.clone());

		let response =
			send_update(&setup, &user.access_token, workspace.id, deployment, body).await;
		assert_eq!(
			response.status_code(),
			StatusCode::BAD_REQUEST,
			"env var {key:?}={value:?} must be rejected"
		);
	}
}

// ---------- create / update: secrets must belong to the same workspace ----------

#[tokio::test]
async fn create_deployment_with_foreign_secret_is_refused() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let other_workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	// The secret exists and the user can see it — it just lives elsewhere.
	let foreign_secret = setup
		.create_test_secret(&user.access_token, other_workspace.id)
		.await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details.environment_variables.insert(
		"API_KEY".to_string(),
		EnvironmentVariableValue::Secret {
			from_secret: foreign_secret.id,
		},
	);

	let response = send_create(&setup, &user.access_token, workspace.id, body).await;

	assert!(
		response.status_code().is_client_error(),
		"a deployment must not reference a secret from another workspace, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn create_deployment_with_own_secret_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;
	let secret = setup
		.create_test_secret(&user.access_token, workspace.id)
		.await;

	let mut body = patr_body(repo.id, runner.id, mt);
	body.running_details.environment_variables.insert(
		"API_KEY".to_string(),
		EnvironmentVariableValue::Secret {
			from_secret: secret.id,
		},
	);

	let response = send_create(&setup, &user.access_token, workspace.id, body).await;

	assert!(
		response.status_code().is_success(),
		"a secret from the same workspace should be accepted, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn update_deployment_with_foreign_secret_is_refused() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let other_workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let mt = first_machine_type(&setup, workspace.id).await;

	let mut create_body = patr_body(repo.id, runner.id, mt);
	create_body.running_details.environment_variables.insert(
		"FOO".to_string(),
		EnvironmentVariableValue::String("bar".to_string()),
	);
	let deployment = send_create(&setup, &user.access_token, workspace.id, create_body)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>()
		.response
		.id
		.id;

	let foreign_secret = setup
		.create_test_secret(&user.access_token, other_workspace.id)
		.await;

	let mut body = full_update(&setup, &user.access_token, workspace.id, deployment).await;
	body.running_details.environment_variables.insert(
		"API_KEY".to_string(),
		EnvironmentVariableValue::Secret {
			from_secret: foreign_secret.id,
		},
	);

	let response = send_update(&setup, &user.access_token, workspace.id, deployment, body).await;

	assert!(
		response.status_code().is_client_error(),
		"an update must not reference a secret from another workspace, got {}",
		response.status_code()
	);

	// The refusal rolls back the delete-and-reinsert, so the existing
	// environment variables must be left untouched rather than wiped.
	let info = get_info(&setup, &user.access_token, workspace.id, deployment).await;
	assert_eq!(
		info.running_details.environment_variables.get("FOO"),
		Some(&EnvironmentVariableValue::String("bar".to_string())),
		"a refused update must leave the existing env vars in place"
	);
	assert!(
		!info
			.running_details
			.environment_variables
			.contains_key("API_KEY"),
		"a refused update must not have written the foreign reference"
	);
}
