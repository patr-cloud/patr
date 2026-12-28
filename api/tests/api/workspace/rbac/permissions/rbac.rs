use std::collections::BTreeSet;

use models::{
	api::workspace::rbac::{role::*, user::*},
	rbac::{DeploymentPermission, Permission},
	utils::ListResourceQuery,
};

use super::{all, setup_permission_test};
use crate::prelude::*;

#[tokio::test]
async fn rbac_view_roles_grants_access() {
	let setup = setup().await.expect("failed to setup test server");
	let (_admin, ws_id, user_b) =
		setup_permission_test(&setup, vec![(Permission::ViewRoles, all())]).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: ws_id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_success());
}

#[tokio::test]
async fn rbac_modify_roles_grants_access() {
	let setup = setup().await.expect("failed to setup test server");
	let (_admin, ws_id, user_b) =
		setup_permission_test(&setup, vec![(Permission::ModifyRoles, all())]).await;

	// Role creation rejects empty permissions with `WrongParameters`, so seed
	// one harmless permission.
	let permissions = vec![setup.get_permission_id(Permission::ViewRoles)];

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: ws_id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test".to_string(),
						is_immutable: false,
					},
					permissions: permissions.into_iter().collect(),
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_success());
}

#[tokio::test]
async fn rbac_view_roles_denied_without_permission() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;

	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::Deployment(DeploymentPermission::View))],
		)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"user without viewRoles should be denied"
	);
}

#[tokio::test]
async fn rbac_modify_roles_denied_without_permission() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;

	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ViewRoles)],
		)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: workspace.id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::new(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"user without modifyRoles should be denied"
	);
}

#[tokio::test]
async fn rbac_view_does_not_grant_modify() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;

	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ViewRoles)],
		)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	// List roles should succeed
	let r_list = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(r_list.status_code().is_success());

	// Create role should fail
	let r_create = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: workspace.id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::new(),
				})
				.build(),
		)
		.await;
	assert!(
		r_create.status_code().is_client_error(),
		"viewRoles should not grant modifyRoles"
	);
}

/// A `q` matching only a role in another workspace finds nothing in this one,
/// and doesn't count it, even for a caller who is super admin of both.
#[tokio::test]
async fn rbac_list_roles_q_excludes_other_workspace() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	setup
		.create_test_role(&user.access_token, workspace_a.id)
		.await;
	let role_b = setup
		.create_test_role(&user.access_token, workspace_b.id)
		.await;

	for (workspace_id, expected_ids) in
		[(workspace_a.id, vec![]), (workspace_b.id, vec![role_b.id])]
	{
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListAllRolesRequest>::builder()
					.path(ListAllRolesPath { workspace_id })
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: Some(role_b.name.to_uppercase()),
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListAllRolesRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!(
			expected_ids.len().to_string(),
			response.header("x-total-count")
		);
		let body = response.json::<ApiSuccessResponseBody<ListAllRolesResponse>>();
		assert_eq!(
			expected_ids,
			body.response
				.roles
				.iter()
				.map(|role| role.id)
				.collect::<Vec<_>>()
		);
	}
}

/// A member without viewRoles can't list members, and `q` changes nothing
/// about that.
#[tokio::test]
async fn rbac_list_members_q_denied_without_view_roles() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::Deployment(DeploymentPermission::View))],
		)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	for q in [None, Some(admin.email.clone())] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListUsersInWorkspaceRequest>::builder()
					.path(ListUsersInWorkspacePath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: q.clone(),
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListUsersInWorkspaceRequestHeaders {
						authorization: user_b.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!(401, response.status_code().as_u16(), "q = {q:?}");
	}
}
