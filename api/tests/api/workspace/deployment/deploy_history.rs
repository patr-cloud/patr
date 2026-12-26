use models::{
	ApiSuccessResponseBody,
	api::workspace::deployment::{deploy_history::*, *},
	rbac::{DeploymentPermission, Permission},
	utils::{ListResourceQuery, Uuid},
};

use crate::prelude::*;

/// Insert a row directly into `deployment_deploy_history`. Bypasses the
/// real deploy-on-push flow; sufficient for testing the read/delete/revert
/// endpoints.
async fn seed_deploy_history(
	setup: &TestSetup,
	deployment_id: Uuid,
	repository_id: Uuid,
	image_digest: &str,
	created_offset: &str,
) {
	setup
		.execute_sql(&format!(
			"INSERT INTO deployment_deploy_history \
			 (deployment_id, image_digest, repository_id, created) \
			 VALUES ('{}', '{}', '{}', NOW() - INTERVAL '{}')",
			deployment_id, image_digest, repository_id, created_offset
		))
		.await;
}

#[tokio::test]
async fn list_deploy_history_empty() {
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
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>();

	assert!(response.response.deploys.is_empty());
}

#[tokio::test]
async fn list_deploy_history_after_multiple_deploys() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let oldest = "sha256:1111111111111111111111111111111111111111111111111111111111111111";
	let middle = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
	let newest = "sha256:3333333333333333333333333333333333333333333333333333333333333333";

	seed_deploy_history(&setup, deployment.id, repo.id, oldest, "3 hours").await;
	seed_deploy_history(&setup, deployment.id, repo.id, middle, "2 hours").await;
	seed_deploy_history(&setup, deployment.id, repo.id, newest, "1 hour").await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>();

	let digests: Vec<_> = response
		.response
		.deploys
		.iter()
		.map(|d| d.image_digest.as_str())
		.collect();

	assert_eq!(digests, vec![newest, middle, oldest]);
}

/// page/count slice the deploy history, pages don't overlap, and every page
/// reports the full total.
#[tokio::test]
async fn list_deploy_history_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	for i in 1..=5 {
		seed_deploy_history(
			&setup,
			deployment.id,
			repo.id,
			&format!("sha256:{}", i.to_string().repeat(64)),
			&format!("{i} hours"),
		)
		.await;
	}

	let mut pages = Vec::new();
	for page in 0..3usize {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
					.path(ListDeploymentDeployHistoryPath {
						workspace_id: workspace.id,
						deployment_id: deployment.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: None,
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListDeploymentDeployHistoryRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		assert_eq!("5", response.header("x-total-count"));
		pages.push(response.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>());
	}
	assert_eq!(2, pages[0].response.deploys.len());
	assert_eq!(2, pages[1].response.deploys.len());
	assert_eq!(1, pages[2].response.deploys.len());
	let digests = pages
		.iter()
		.flat_map(|page| page.response.deploys.iter().map(|d| d.image_digest.clone()))
		.collect::<std::collections::BTreeSet<_>>();
	assert_eq!(
		5,
		digests.len(),
		"the three pages should cover 5 distinct deploys"
	);
}

#[tokio::test]
async fn delete_deploy_history_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let digest = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
	seed_deploy_history(&setup, deployment.id, repo.id, digest, "1 hour").await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteDeploymentDeployHistoryRequest>::builder()
				.path(DeleteDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(DeleteDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			DeleteDeploymentDeployHistoryResponse,
		));

	let after = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>();

	assert!(after.response.deploys.is_empty());
}

#[tokio::test]
async fn delete_deploy_history_nonexistent() {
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
			ApiRequest::<DeleteDeploymentDeployHistoryRequest>::builder()
				.path(DeleteDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest:
						"sha256:0000000000000000000000000000000000000000000000000000000000000000"
							.to_string(),
				})
				.headers(DeleteDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"deleting an unknown deploy history row should fail"
	);
}

#[tokio::test]
async fn revert_deployment_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let target = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
	seed_deploy_history(&setup, deployment.id, repo.id, target, "30 minutes").await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: target.to_string(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(RevertDeploymentResponse));
}

#[tokio::test]
async fn revert_deployment_nonexistent_digest() {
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
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest:
						"sha256:0000000000000000000000000000000000000000000000000000000000000000"
							.to_string(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"reverting to an unknown digest should fail"
	);
}

#[tokio::test]
async fn list_deploy_history_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	seed_deploy_history(
		&setup,
		deployment.id,
		repo.id,
		"sha256:1111111111111111111111111111111111111111111111111111111111111111",
		"1 hour",
	)
	.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 10,
					page: 50,
					additional_query: (),
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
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

/// `q` matches part of a deploy's image digest, while the `imageDigest` filter
/// still only matches a whole digest.
#[tokio::test]
async fn list_deploy_history_q_matches_part_of_digest() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let wanted = format!("sha256:{}{}", "a".repeat(32), "b".repeat(32));
	seed_deploy_history(&setup, deployment.id, repo.id, &wanted, "2 hours").await;
	seed_deploy_history(
		&setup,
		deployment.id,
		repo.id,
		&format!("sha256:{}", "c".repeat(64)),
		"1 hour",
	)
	.await;

	for (search, q, expected) in [
		(
			Default::default(),
			Some("AB".to_string()),
			vec![wanted.clone()],
		),
		(
			DeploymentDeployHistorySearchParams {
				image_digest: Some("ab".to_string()),
				..Default::default()
			},
			None,
			vec![],
		),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
					.path(ListDeploymentDeployHistoryPath {
						workspace_id: workspace.id,
						deployment_id: deployment.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search,
						q,
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListDeploymentDeployHistoryRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!(expected.len().to_string(), response.header("x-total-count"));
		let body = response.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>();
		assert_eq!(
			expected,
			body.response
				.deploys
				.iter()
				.map(|deploy| deploy.image_digest.clone())
				.collect::<Vec<_>>()
		);
	}
}

/// Lists a deployment's deploy history with `q`, under the given workspace's
/// path.
async fn list_deploy_history_with_q(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	deployment_id: Uuid,
	q: Option<String>,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id,
					deployment_id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q,
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// A `q` matching only a deploy in another workspace finds nothing in this
/// workspace's deployment, and doesn't count it. That deployment can't be
/// listed under this workspace's path either, with or without `q`.
#[tokio::test]
async fn list_deploy_history_q_excludes_other_workspace() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let mut deployments = Vec::new();
	for (digest_char, offset) in [('a', "2 hours"), ('b', "1 hour")] {
		let workspace = setup.create_test_workspace(&user.access_token).await;
		let runner = setup
			.create_test_runner(&user.access_token, workspace.id)
			.await;
		let deployment = setup
			.create_test_deployment(&user.access_token, workspace.id, runner.id)
			.await;
		let repo = setup
			.create_test_container_repo(&user.access_token, workspace.id)
			.await;
		let digest = format!("sha256:{}", digest_char.to_string().repeat(64));
		seed_deploy_history(&setup, deployment.id, repo.id, &digest, offset).await;
		deployments.push((workspace.id, deployment.id));
	}
	let [(workspace_a, deployment_a), (workspace_b, deployment_b)] = deployments[..] else {
		unreachable!();
	};
	let q_b = "B".repeat(8);

	let response = list_deploy_history_with_q(
		&setup,
		&user.access_token,
		workspace_a,
		deployment_a,
		Some(q_b.clone()),
	)
	.await;
	assert_eq!("0", response.header("x-total-count"));
	let body = response.json::<ApiSuccessResponseBody<ListDeploymentDeployHistoryResponse>>();
	assert!(body.response.deploys.is_empty());

	let response = list_deploy_history_with_q(
		&setup,
		&user.access_token,
		workspace_b,
		deployment_b,
		Some(q_b.clone()),
	)
	.await;
	assert_eq!(
		"1",
		response.header("x-total-count"),
		"q should find the deploy in its own workspace"
	);

	for q in [None, Some(q_b)] {
		let response = list_deploy_history_with_q(
			&setup,
			&user.access_token,
			workspace_a,
			deployment_b,
			q.clone(),
		)
		.await;
		assert_eq!(401, response.status_code().as_u16(), "q = {q:?}");
	}
}

#[tokio::test]
async fn revert_deployment_sets_current_live_digest() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let digest = "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
	seed_deploy_history(&setup, deployment.id, repo.id, digest, "30 minutes").await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(RevertDeploymentResponse));

	let info = setup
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
	assert_eq!(
		info.response.deployment.current_live_digest.as_deref(),
		Some(digest),
		"revert should set current_live_digest"
	);
}

#[tokio::test]
async fn delete_current_live_digest_entry_fk_500() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let digest = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
	seed_deploy_history(&setup, deployment.id, repo.id, digest, "10 minutes").await;

	// Make this digest the current live one.
	setup
		.make_web_dashboard_call(
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(RevertDeploymentResponse));

	// deployment.current_live_digest FKs the history row → delete hits the FK.
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteDeploymentDeployHistoryRequest>::builder()
				.path(DeleteDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(DeleteDeploymentDeployHistoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_server_error(),
		"deleting the current-live-digest entry should hit the FK → 500, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn deploy_history_list_requires_view() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let runner = setup
		.create_test_runner(&admin.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&admin.access_token, workspace.id, runner.id)
		.await;

	// A member with deployment::create (but not view) cannot list history.
	let perms = vec![setup.get_permission_id(Permission::Deployment(DeploymentPermission::Create))];
	let role = setup
		.create_role_with_permissions(&admin.access_token, workspace.id, perms)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: member.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"listing deploy-history requires deployment::view"
	);
}

#[tokio::test]
async fn deploy_history_revert_delete_require_edit() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let runner = setup
		.create_test_runner(&admin.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&admin.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&admin.access_token, workspace.id)
		.await;
	let digest = "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
	seed_deploy_history(&setup, deployment.id, repo.id, digest, "10 minutes").await;

	// A view-only member cannot revert or delete history (both need edit).
	let perms = vec![setup.get_permission_id(Permission::Deployment(DeploymentPermission::View))];
	let role = setup
		.create_role_with_permissions(&admin.access_token, workspace.id, perms)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let revert = setup
		.make_web_dashboard_call(
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: member.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(
		revert.status_code().is_client_error(),
		"revert requires deployment::edit"
	);

	let delete = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteDeploymentDeployHistoryRequest>::builder()
				.path(DeleteDeploymentDeployHistoryPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(DeleteDeploymentDeployHistoryRequestHeaders {
					authorization: member.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(
		delete.status_code().is_client_error(),
		"delete history requires deployment::edit"
	);
}

#[tokio::test]
async fn revert_deployment_to_current() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let deployment = setup
		.create_test_deployment(&user.access_token, workspace.id, runner.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let digest = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
	seed_deploy_history(&setup, deployment.id, repo.id, digest, "10 minutes").await;
	setup
		.execute_sql(&format!(
			"UPDATE deployment SET current_live_digest = '{}' WHERE id = '{}'",
			digest, deployment.id
		))
		.await;

	// Handler unconditionally re-applies the digest, so reverting to the
	// current one is a no-op success.
	setup
		.make_web_dashboard_call(
			ApiRequest::<RevertDeploymentRequest>::builder()
				.path(RevertDeploymentPath {
					workspace_id: workspace.id,
					deployment_id: deployment.id,
					image_digest: digest.to_string(),
				})
				.headers(RevertDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(RevertDeploymentResponse));
}
