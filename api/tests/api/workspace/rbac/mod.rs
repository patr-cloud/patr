use std::collections::BTreeSet;

use models::{
	ApiSuccessResponseBody,
	api::workspace::rbac::{role::*, user::*, *},
	rbac::Permission,
	utils::ListResourceQuery,
};

use crate::prelude::*;

pub mod invite;
pub mod permissions;
pub mod resource_type;

#[tokio::test]
async fn list_all_permissions_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllPermissionsRequest>::builder()
				.path(ListAllPermissionsPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllPermissionsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllPermissionsResponse>>();

	assert!(
		!response.response.permissions.is_empty(),
		"permissions list should not be empty"
	);
}

#[tokio::test]
async fn list_all_resource_types_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllResourceTypesRequest>::builder()
				.path(ListAllResourceTypesPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllResourceTypesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllResourceTypesResponse>>();

	assert!(
		!response.response.resource_types.is_empty(),
		"resource types list should not be empty"
	);
}

#[tokio::test]
async fn get_current_permissions_super_admin() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetCurrentPermissionsRequest>::builder()
				.path(GetCurrentPermissionsPath {
					workspace_id: workspace.id,
				})
				.headers(GetCurrentPermissionsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetCurrentPermissionsResponse>>();

	assert!(
		response.response.permissions.is_super_admin(),
		"workspace creator should be super admin"
	);
}

#[tokio::test]
async fn create_role_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;
	assert!(!role.name.is_empty());
}

#[tokio::test]
async fn list_roles_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let _role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllRolesResponse>>();

	assert!(!response.response.roles.is_empty());
}

/// Paging through the role list covers every role exactly once, and every page
/// reports the same total.
#[tokio::test]
async fn list_roles_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	for _ in 0..3 {
		setup
			.create_test_role(&user.access_token, workspace.id)
			.await;
	}

	let mut totals = BTreeSet::new();
	let mut ids = BTreeSet::new();
	let mut listed = 0;
	for page in 0usize.. {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListAllRolesRequest>::builder()
					.path(ListAllRolesPath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: None,
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListAllRolesRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		let total = response
			.header("x-total-count")
			.to_str()
			.unwrap()
			.parse::<usize>()
			.unwrap();
		totals.insert(total);
		let roles = response
			.json::<ApiSuccessResponseBody<ListAllRolesResponse>>()
			.response
			.roles;
		listed += roles.len();
		ids.extend(roles.into_iter().map(|role| role.id));
		if listed >= total {
			break;
		}
	}
	assert_eq!(1, totals.len(), "every page should report the same total");
	assert_eq!(totals.first(), Some(&ids.len()));
	assert_eq!(listed, ids.len(), "pages should not overlap");
}

/// A non-zero page past the end of the role list is rejected as out of
/// bounds.
#[tokio::test]
async fn list_roles_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 10,
					page: 50,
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
		400,
		response.status_code().as_u16(),
		"a page past the end should be PageOutOfBounds (400)"
	);
}

/// `q` matches a role by its name or by its description, and the total count
/// only covers the matches.
#[tokio::test]
async fn list_roles_q_matches_name_or_description() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let by_name = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;
	let description = random_name(12);
	let by_description = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: workspace.id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: random_name(8),
						description: format!("reviews {description} weekly"),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateNewRoleResponse>>()
		.response
		.id
		.id;

	for (q, expected_id) in [
		(by_name.name.to_uppercase(), by_name.id),
		(description.clone(), by_description),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListAllRolesRequest>::builder()
					.path(ListAllRolesPath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: Some(q),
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

		assert_eq!("1", response.header("x-total-count"));
		let body = response.json::<ApiSuccessResponseBody<ListAllRolesResponse>>();
		assert_eq!(1, body.response.roles.len());
		assert_eq!(expected_id, body.response.roles[0].id);
	}
}

#[tokio::test]
async fn get_role_info_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetRoleInfoRequest>::builder()
				.path(GetRoleInfoPath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(GetRoleInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetRoleInfoResponse>>();

	assert_eq!(role.name, response.response.role.name);
}

#[tokio::test]
async fn update_role_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;
	let new_name = random_name(8);

	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: new_name.clone(),
						description: "test role".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateRoleResponse));
}

#[tokio::test]
async fn delete_role_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(DeleteRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(DeleteRoleQuery {
					remove_bindings: false,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(DeleteRoleResponse));
}

#[tokio::test]
async fn list_role_bindings_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListRoleBindingsRequest>::builder()
				.path(ListRoleBindingsPath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(ListRoleBindingsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListRoleBindingsResponse>>();

	// New role, nobody holds it yet
	assert!(response.response.bindings.is_empty());
}

#[tokio::test]
async fn list_role_bindings_filters_by_role() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role_a = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let role_b = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	let user_a = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role_a.id)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role_b.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListRoleBindingsRequest>::builder()
				.path(ListRoleBindingsPath {
					workspace_id: workspace.id,
					role_id: role_a.id,
				})
				.headers(ListRoleBindingsRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListRoleBindingsResponse>>();

	// Must return only role_a's holder, not role_b's — the query has to filter
	// by role_id, not just workspace_id.
	let holders = response
		.response
		.bindings
		.iter()
		.map(|binding| binding.actor.id)
		.collect::<Vec<_>>();
	assert_eq!(holders, vec![user_a.user_id]);
	assert!(!holders.contains(&user_b.user_id));
	assert!(matches!(
		response.response.bindings[0].actor.data,
		WorkspaceActor::User(_)
	));
	assert_eq!(workspace.id, response.response.bindings[0].resource_id);
}

/// A service account holding the role is listed alongside the members holding
/// it, each with the resource its binding applies at.
#[tokio::test]
async fn list_role_bindings_includes_service_accounts() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;
	let service_account = setup
		.create_test_service_account(
			&admin.access_token,
			workspace.id,
			vec![RoleBindingGrant {
				role_id: role.id,
				resource_id: workspace.id,
			}],
		)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListRoleBindingsRequest>::builder()
				.path(ListRoleBindingsPath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(ListRoleBindingsRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListRoleBindingsResponse>>();

	let bindings = response.response.bindings;
	assert_eq!(2, bindings.len());
	assert!(
		bindings.iter().any(|binding| {
			binding.actor.id == member.user_id &&
				matches!(binding.actor.data, WorkspaceActor::User(_))
		}),
		"the member should be listed as a user"
	);
	assert!(
		bindings.iter().any(|binding| {
			binding.actor.id == service_account.id &&
				matches!(
					&binding.actor.data,
					WorkspaceActor::ServiceAccount(account) if account.name == service_account.name
				)
		}),
		"the service account should be listed as one"
	);
	assert!(
		bindings
			.iter()
			.all(|binding| binding.resource_id == workspace.id)
	);
}

#[tokio::test]
async fn list_role_bindings_of_unknown_role_is_not_found() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListRoleBindingsRequest>::builder()
				.path(ListRoleBindingsPath {
					workspace_id: workspace.id,
					role_id: Uuid::new_v4(),
				})
				.headers(ListRoleBindingsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(StatusCode::NOT_FOUND, response.status_code());
}

#[tokio::test]
async fn list_users_in_workspace_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListUsersInWorkspaceRequest>::builder()
				.path(ListUsersInWorkspacePath {
					workspace_id: workspace.id,
				})
				.headers(ListUsersInWorkspaceRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListUsersInWorkspaceResponse>>();

	// The owner holds super-admin rights on the workspace directly rather than
	// through a role, so they have no `workspace_user` rows — but they're a
	// member all the same, and the endpoint UNIONs them in so the UI doesn't
	// have to synthesise the row itself.
	assert_eq!(response.response.users.len(), 1);
	let owner = &response.response.users[0];
	assert_eq!(owner.user.id, user.user_id);
	assert_eq!(owner.user.email, user.email);
	assert!(owner.is_owner, "the creator must be flagged as the owner");
	assert!(
		owner.role_bindings.is_empty(),
		"the owner's access doesn't come from a role"
	);
}

/// page/count slice the member list, pages don't overlap, and every page
/// reports the full total.
#[tokio::test]
async fn list_users_in_workspace_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;
	for _ in 0..4 {
		setup
			.add_user_to_workspace_with_role(&user.access_token, workspace.id, role.id)
			.await;
	}

	let mut pages = Vec::new();
	for page in 0..3usize {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListUsersInWorkspaceRequest>::builder()
					.path(ListUsersInWorkspacePath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: None,
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListUsersInWorkspaceRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		assert_eq!("5", response.header("x-total-count"));
		pages.push(response.json::<ApiSuccessResponseBody<ListUsersInWorkspaceResponse>>());
	}
	assert_eq!(2, pages[0].response.users.len());
	assert_eq!(2, pages[1].response.users.len());
	assert_eq!(1, pages[2].response.users.len());
	let ids = pages
		.iter()
		.flat_map(|page| page.response.users.iter().map(|u| u.user.id))
		.collect::<BTreeSet<_>>();
	assert_eq!(
		5,
		ids.len(),
		"the three pages should cover 5 distinct members"
	);
}

/// A non-zero page past the end of the member list is rejected as out of
/// bounds.
#[tokio::test]
async fn list_users_in_workspace_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListUsersInWorkspaceRequest>::builder()
				.path(ListUsersInWorkspacePath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 10,
					page: 50,
					additional_query: (),
				})
				.headers(ListUsersInWorkspaceRequestHeaders {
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

/// `q` matches a member by email, first name, last name or full name, and the
/// total count only covers the matches.
#[tokio::test]
async fn list_users_in_workspace_q_matches_email_or_name() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;
	let named = setup
		.add_user_to_workspace_with_role(&user.access_token, workspace.id, role.id)
		.await;
	let by_email = setup
		.add_user_to_workspace_with_role(&user.access_token, workspace.id, role.id)
		.await;
	let first_name = random_name(8);
	let last_name = random_name(8);
	setup
		.execute_sql(&format!(
			"UPDATE \"user\" SET first_name = '{first_name}', last_name = '{last_name}' WHERE id \
			 = '{}';",
			named.user_id
		))
		.await;

	for (q, expected_id) in [
		(by_email.email.to_uppercase(), by_email.user_id),
		(first_name.clone(), named.user_id),
		(last_name.clone(), named.user_id),
		(format!("{first_name} {last_name}"), named.user_id),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListUsersInWorkspaceRequest>::builder()
					.path(ListUsersInWorkspacePath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: Some(q.clone()),
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListUsersInWorkspaceRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!("1", response.header("x-total-count"), "q = {q}");
		let body = response.json::<ApiSuccessResponseBody<ListUsersInWorkspaceResponse>>();
		assert_eq!(1, body.response.users.len(), "q = {q}");
		assert_eq!(expected_id, body.response.users[0].user.id, "q = {q}");
	}
}

#[tokio::test]
async fn update_user_roles_works() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	// Verify user B is in the workspace
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListUsersInWorkspaceRequest>::builder()
				.path(ListUsersInWorkspacePath {
					workspace_id: workspace.id,
				})
				.headers(ListUsersInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListUsersInWorkspaceResponse>>();

	assert!(
		response
			.response
			.users
			.iter()
			.any(|u| u.user.id == user_b.user_id)
	);
}

#[tokio::test]
async fn remove_user_from_workspace_works() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<RemoveUserFromWorkspaceRequest>::builder()
				.path(RemoveUserFromWorkspacePath {
					workspace_id: workspace.id,
					user_id: user_b.user_id,
				})
				.headers(RemoveUserFromWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(RemoveUserFromWorkspaceQuery {
					cancel_invites: false,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			RemoveUserFromWorkspaceResponse,
		));

	// Verify user B is gone
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListUsersInWorkspaceRequest>::builder()
				.path(ListUsersInWorkspacePath {
					workspace_id: workspace.id,
				})
				.headers(ListUsersInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListUsersInWorkspaceResponse>>();

	assert!(
		!response
			.response
			.users
			.iter()
			.any(|u| u.user.id == user_b.user_id)
	);
}

#[tokio::test]
async fn get_current_permissions_member() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;

	let view_roles_id = setup.get_permission_id(Permission::ViewRoles);

	let role = setup
		.create_role_with_permissions(&admin.access_token, workspace.id, vec![view_roles_id])
		.await;

	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetCurrentPermissionsRequest>::builder()
				.path(GetCurrentPermissionsPath {
					workspace_id: workspace.id,
				})
				.headers(GetCurrentPermissionsRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetCurrentPermissionsResponse>>();

	assert!(
		response.response.permissions.is_member(),
		"user B should be a member, not super admin"
	);
}

#[tokio::test]
async fn rbac_unauthorized() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: BearerToken::from_str("invalid-token").unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}

#[tokio::test]
async fn create_role_duplicate_name() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: workspace.id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: role.name.clone(),
						description: "duplicate".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::new(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for duplicate role name, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn delete_role_in_use() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let _user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(DeleteRoleRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(DeleteRoleQuery {
					remove_bindings: false,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected RoleInUse for role still assigned to a user, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn delete_role_nonexistent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: workspace.id,
					role_id: Uuid::nil(),
				})
				.headers(DeleteRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(DeleteRoleQuery {
					remove_bindings: false,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected RoleDoesNotExist for missing role, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn update_role_nonexistent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: Uuid::nil(),
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test role".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected RoleDoesNotExist for missing role, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn update_role_add_permissions() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let perms = vec![setup.get_permission_id(Permission::ViewRoles)];

	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test role".to_string(),
						is_immutable: false,
					},
					permissions: perms.into_iter().collect(),
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateRoleResponse));

	// Read back; the role should now have one permission entry.
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetRoleInfoRequest>::builder()
				.path(GetRoleInfoPath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(GetRoleInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetRoleInfoResponse>>();

	assert!(
		!response.response.permissions.is_empty(),
		"role should have at least one permission after update"
	);
}

#[tokio::test]
async fn update_role_remove_permissions() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	// Start with two permissions.
	let perms = vec![
		setup.get_permission_id(Permission::ViewRoles),
		setup.get_permission_id(Permission::ModifyRoles),
	];
	let role = setup
		.create_role_with_permissions(&user.access_token, workspace.id, perms)
		.await;

	// Replace with just one permission.
	let next = vec![setup.get_permission_id(Permission::ViewRoles)];

	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test role".to_string(),
						is_immutable: false,
					},
					permissions: next.into_iter().collect(),
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(UpdateRoleResponse));

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetRoleInfoRequest>::builder()
				.path(GetRoleInfoPath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(GetRoleInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetRoleInfoResponse>>();

	assert_eq!(
		response.response.permissions.len(),
		1,
		"role should have exactly one permission after removing one"
	);
}

#[tokio::test]
async fn update_user_roles_nonexistent_user() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: workspace.id,
					user_id: Uuid::nil(),
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest {
					roles: vec![RoleBindingGrant {
						role_id: role.id,
						resource_id: workspace.id,
					}],
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected UserNotFound for nonexistent user, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn update_user_roles_nonexistent_role() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let user_b = setup.create_test_user().await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: workspace.id,
					user_id: user_b.user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest {
					roles: vec![RoleBindingGrant {
						role_id: Uuid::nil(),
						resource_id: workspace.id,
					}],
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected RoleDoesNotExist for nonexistent role, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn update_user_roles_rejects_service_accounts() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;
	let modify_roles = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ModifyRoles)],
		)
		.await;
	let service_account = setup
		.create_test_service_account(
			&admin.access_token,
			workspace.id,
			vec![RoleBindingGrant {
				role_id: modify_roles.id,
				resource_id: workspace.id,
			}],
		)
		.await;

	// A binding's creator must be a user, so a service account may not
	// change anyone's roles even when it holds ModifyRoles.
	let response = setup
		.make_api_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: workspace.id,
					user_id: user_b.user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: BearerToken::from_str(&service_account.token).unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest {
					roles: vec![RoleBindingGrant {
						role_id: modify_roles.id,
						resource_id: workspace.id,
					}],
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected a service account to be refused, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn create_role_invalid_name() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let perms = vec![setup.get_permission_id(Permission::ViewRoles)];

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: workspace.id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: "!!!".to_string(),
						description: "test".to_string(),
						is_immutable: false,
					},
					permissions: perms.into_iter().collect(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"role name failing RESOURCE_NAME_REGEX should be rejected"
	);
}

#[tokio::test]
async fn update_user_roles_idempotent() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	// Call update_user_roles a second time with the same role — handler should
	// treat membership idempotently (replaces roles, no error).
	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: workspace.id,
					user_id: user_b.user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest {
					roles: vec![RoleBindingGrant {
						role_id: role.id,
						resource_id: workspace.id,
					}],
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			UpdateUserRolesInWorkspaceResponse,
		));
}

#[tokio::test]
async fn update_user_roles_empty_keeps_membership() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let user_b = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	// An empty roles list drops the user's bindings but keeps them a member
	// — removal is RemoveUserFromWorkspace's job.
	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: workspace.id,
					user_id: user_b.user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest { roles: vec![] })
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			UpdateUserRolesInWorkspaceResponse,
		));

	let is_member: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
		"SELECT EXISTS(SELECT 1 FROM workspace_user WHERE user_id = '{}' AND workspace_id = '{}')",
		user_b.user_id, workspace.id
	)))
	.fetch_one(setup.database())
	.await
	.expect("membership query");
	assert!(is_member, "empty roles must keep the membership row");

	let bindings: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
		"SELECT COUNT(*) FROM role_binding rb JOIN workspace_user wu ON wu.actor_id = rb.actor_id \
		 WHERE wu.user_id = '{}' AND rb.workspace_id = '{}'",
		user_b.user_id, workspace.id
	)))
	.fetch_one(setup.database())
	.await
	.expect("binding query");
	assert_eq!(0, bindings, "empty roles must drop every binding");
}

#[tokio::test]
async fn delete_role_soft_deletes_resource_row() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.query(DeleteRoleQuery {
					remove_bindings: false,
				})
				.headers(DeleteRoleRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(DeleteRoleRequest)
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(DeleteRoleResponse));

	// The role's resource row is tombstoned like every other deleted
	// resource, not leaked live.
	let deleted: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
		"SELECT deleted IS NOT NULL FROM resource WHERE id = '{}'",
		role.id
	)))
	.fetch_one(setup.database())
	.await
	.expect("resource query");
	assert!(deleted, "deleted role must tombstone its resource row");
}

#[tokio::test]
async fn remove_user_from_workspace_not_member() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<RemoveUserFromWorkspaceRequest>::builder()
				.path(RemoveUserFromWorkspacePath {
					workspace_id: workspace.id,
					user_id: Uuid::nil(),
				})
				.headers(RemoveUserFromWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(RemoveUserFromWorkspaceQuery {
					cancel_invites: false,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected UserNotFound for non-member removal, got {}",
		response.status_code()
	);
}

/// Helper: attempt CreateNewRole with a given `description`, return the
/// response.
async fn create_role_with_description(
	setup: &TestSetup,
	user: &TestUser,
	workspace_id: Uuid,
	description: &str,
) -> ::axum_test::TestResponse {
	let permissions = vec![setup.get_permission_id(Permission::ViewRoles)];
	setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath { workspace_id })
				.headers(CreateNewRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: random_name(8),
						description: description.to_string(),
						is_immutable: false,
					},
					permissions: permissions.into_iter().collect(),
				})
				.build(),
		)
		.await
}

#[tokio::test]
async fn create_role_rejects_xss_in_description() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response =
		create_role_with_description(&setup, &user, workspace.id, "<script>alert(1)</script>")
			.await;
	assert!(
		response.status_code().is_client_error(),
		"expected 4xx for HTML in description, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn create_role_rejects_over_500_char_description() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response =
		create_role_with_description(&setup, &user, workspace.id, &"a".repeat(501)).await;
	assert!(
		response.status_code().is_client_error(),
		"expected 4xx for over-length description, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn create_role_substitutes_default_text_for_empty_description() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	// Empty description should NOT 4xx — the handler substitutes a default.
	let response = create_role_with_description(&setup, &user, workspace.id, "").await;
	assert!(
		response.status_code().is_success(),
		"empty description should be accepted (default substituted), got {}",
		response.status_code()
	);

	// Fetch the role and confirm the default was stored.
	let role_id = response
		.json::<ApiSuccessResponseBody<CreateNewRoleResponse>>()
		.response
		.id
		.id;

	let role = setup
		.make_web_dashboard_call(
			ApiRequest::<GetRoleInfoRequest>::builder()
				.path(GetRoleInfoPath {
					workspace_id: workspace.id,
					role_id,
				})
				.headers(GetRoleInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetRoleInfoResponse>>();

	assert_eq!("No description provided", role.response.role.description);
}

#[tokio::test]
async fn update_role_rejects_xss_in_description() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "<script>alert(1)</script>".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"expected 4xx for HTML in updated description, got {}",
		response.status_code()
	);
}

/// A role in workspace A cannot be read via workspace B's URL by B's owner.
#[tokio::test]
async fn role_cross_workspace_get_denied() {
	let setup = setup().await.expect("failed to setup test server");
	let owner_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&owner_a.access_token).await;
	let role_a = setup.create_test_role(&owner_a.access_token, ws_a.id).await;

	let owner_b = setup.create_test_user().await;
	let ws_b = setup.create_test_workspace(&owner_b.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetRoleInfoRequest>::builder()
				.path(GetRoleInfoPath {
					workspace_id: ws_b.id,
					role_id: role_a.id,
				})
				.headers(GetRoleInfoRequestHeaders {
					authorization: owner_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"reading workspace A's role via workspace B's URL should be denied"
	);
}

/// A role in workspace A cannot be updated via workspace B's URL by B's owner.
#[tokio::test]
async fn role_cross_workspace_update_denied() {
	let setup = setup().await.expect("failed to setup test server");
	let owner_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&owner_a.access_token).await;
	let role_a = setup.create_test_role(&owner_a.access_token, ws_a.id).await;

	let owner_b = setup.create_test_user().await;
	let ws_b = setup.create_test_workspace(&owner_b.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: ws_b.id,
					role_id: role_a.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: owner_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test role".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"updating workspace A's role via workspace B's URL should be denied"
	);
}

/// A role in workspace A cannot be deleted via workspace B's URL by B's owner.
#[tokio::test]
async fn role_cross_workspace_delete_denied() {
	let setup = setup().await.expect("failed to setup test server");
	let owner_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&owner_a.access_token).await;
	let role_a = setup.create_test_role(&owner_a.access_token, ws_a.id).await;

	let owner_b = setup.create_test_user().await;
	let ws_b = setup.create_test_workspace(&owner_b.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: ws_b.id,
					role_id: role_a.id,
				})
				.query(DeleteRoleQuery {
					remove_bindings: false,
				})
				.headers(DeleteRoleRequestHeaders {
					authorization: owner_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"deleting workspace A's role via workspace B's URL should be denied"
	);
}

/// A user cannot add a member to a workspace they don't own/administer.
#[tokio::test]
async fn add_member_to_unowned_workspace_denied() {
	let setup = setup().await.expect("failed to setup test server");
	let owner_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&owner_a.access_token).await;
	let owner_b = setup.create_test_user().await;
	let _ws_b = setup.create_test_workspace(&owner_b.access_token).await;
	let outsider = setup.create_test_user().await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: ws_a.id,
					user_id: outsider.user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: owner_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest { roles: vec![] })
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"adding a member to a workspace you don't own should be denied"
	);
}

/// Creating a workspace seeds the default set of 28 roles (workspace_id = the
/// workspace id).
#[tokio::test]
async fn default_roles_seeded_on_workspace_create() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
		"SELECT COUNT(*) FROM role WHERE workspace_id = '{}'",
		workspace.id
	)))
	.fetch_one(setup.database())
	.await
	.expect("count query");
	assert_eq!(28, count, "a new workspace should seed 28 default roles");
}

#[tokio::test]
async fn default_roles_are_immutable() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let roles = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspace.id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllRolesResponse>>()
		.response
		.roles;
	let seeded = roles
		.iter()
		.find(|role| role.data.is_immutable)
		.expect("a new workspace must seed immutable default roles");

	let update = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: seeded.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "nope".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await;
	assert_eq!(
		update.status_code(),
		StatusCode::FORBIDDEN,
		"updating a seeded default role must be rejected"
	);

	let delete = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: workspace.id,
					role_id: seeded.id,
				})
				.query(DeleteRoleQuery {
					remove_bindings: false,
				})
				.headers(DeleteRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(DeleteRoleRequest)
				.build(),
		)
		.await;
	assert_eq!(
		delete.status_code(),
		StatusCode::FORBIDDEN,
		"deleting a seeded default role must be rejected"
	);
}

#[tokio::test]
async fn create_role_name_too_short() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: workspace.id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: "a".to_string(),
						description: "too short".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::from([setup.get_permission_id(Permission::ViewRoles)]),
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"a role name shorter than 2 chars should be rejected, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn create_role_same_name_across_workspaces() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	let name = random_name(8);

	for ws in [workspace_a.id, workspace_b.id] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<CreateNewRoleRequest>::builder()
					.path(CreateNewRolePath { workspace_id: ws })
					.headers(CreateNewRoleRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.body(CreateNewRoleRequest {
						role: Role {
							name: name.clone(),
							description: "shared name".to_string(),
							is_immutable: false,
						},
						permissions: BTreeSet::from([
							setup.get_permission_id(Permission::ViewRoles)
						]),
					})
					.build(),
			)
			.await;
		assert!(
			response.status_code().is_success(),
			"the same role name should be allowed in each workspace, got {}",
			response.status_code()
		);
	}
}

#[tokio::test]
async fn update_role_empty_permissions_400() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: workspace.id,
					role_id: role.id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: random_name(8),
						description: "test role".to_string(),
						is_immutable: false,
					},
					permissions: BTreeSet::new(),
				})
				.build(),
		)
		.await;
	assert_eq!(
		400,
		response.status_code().as_u16(),
		"a PATCH that empties the permissions map should be 400"
	);
}

#[tokio::test]
async fn update_user_roles_cross_workspace_role() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&admin.access_token).await;
	let workspace_b = setup.create_test_workspace(&admin.access_token).await;
	// A role that belongs to workspace B.
	let role_b = setup
		.create_test_role(&admin.access_token, workspace_b.id)
		.await;
	let user_b = setup.create_test_user().await;

	// Try to grant a workspace-B role to a user in workspace A.
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: workspace_a.id,
					user_id: user_b.user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest {
					roles: vec![RoleBindingGrant {
						role_id: role_b.id,
						resource_id: workspace_a.id,
					}],
				})
				.build(),
		)
		.await;
	assert!(
		response.status_code().is_client_error(),
		"granting a role from another workspace should be rejected, got {}",
		response.status_code()
	);
}
