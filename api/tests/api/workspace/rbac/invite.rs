use std::{
	collections::{BTreeMap, BTreeSet},
	future::Future,
	time::Duration,
};

use apalis::prelude::Data;
use apalis_cron::Tick;
use models::{
	ApiErrorResponseBody,
	api::{
		user::{
			AcceptWorkspaceInviteRequest,
			AcceptWorkspaceInviteRequestHeaders,
			AcceptWorkspaceInviteResponse,
			ListUserWorkspaceInvitesRequest,
			ListUserWorkspaceInvitesRequestHeaders,
			ListUserWorkspaceInvitesResponse,
			PreviewWorkspaceInviteRequest,
			PreviewWorkspaceInviteRequestHeaders,
			PreviewWorkspaceInviteResponse,
			UserWorkspaceInvite,
		},
		workspace::rbac::{role::*, user::*},
	},
	rbac::{Permission, WorkspacePermission},
};

use crate::prelude::*;

/// Invite an email to a workspace with a single role, returning the raw
/// response.
async fn invite(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	email: &str,
	roles: Vec<Uuid>,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<InviteUserToWorkspaceRequest>::builder()
				.path(InviteUserToWorkspacePath { workspace_id })
				.headers(InviteUserToWorkspaceRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(InviteUserToWorkspaceRequest {
					email: email.to_string(),
					roles: roles
						.into_iter()
						.map(|role_id| RoleBindingGrant {
							role_id,
							resource_id: workspace_id,
						})
						.collect(),
				})
				.build(),
		)
		.await
}

/// Accept an invite as the given user.
async fn accept(
	setup: &TestSetup,
	token: &BearerToken,
	invite_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<AcceptWorkspaceInviteRequest>::builder()
				.headers(AcceptWorkspaceInviteRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(AcceptWorkspaceInviteRequest { invite_id })
				.build(),
		)
		.await
}

/// Preview an invite as the given user, without consuming it.
async fn preview(
	setup: &TestSetup,
	token: &BearerToken,
	invite_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<PreviewWorkspaceInviteRequest>::builder()
				.headers(PreviewWorkspaceInviteRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(PreviewWorkspaceInviteRequest { invite_id })
				.build(),
		)
		.await
}

/// Resend an invite as the given user.
async fn resend(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	invite_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ResendWorkspaceInviteRequest>::builder()
				.path(ResendWorkspaceInvitePath {
					workspace_id,
					invite_id,
				})
				.headers(ResendWorkspaceInviteRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// Revoke an invite as the given user.
async fn revoke(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	invite_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<RevokeWorkspaceInviteRequest>::builder()
				.path(RevokeWorkspaceInvitePath {
					workspace_id,
					invite_id,
				})
				.headers(RevokeWorkspaceInviteRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// Change the roles an invite grants, as the given user.
async fn update_roles(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	invite_id: Uuid,
	role_id: Uuid,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateWorkspaceInviteRolesRequest>::builder()
				.path(UpdateWorkspaceInviteRolesPath {
					workspace_id,
					invite_id,
				})
				.headers(UpdateWorkspaceInviteRolesRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateWorkspaceInviteRolesRequest {
					roles: vec![RoleBindingGrant {
						role_id,
						resource_id: workspace_id,
					}],
				})
				.build(),
		)
		.await
}

/// Remove a member from a workspace, as the given user.
async fn remove_member(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	user_id: Uuid,
	cancel_invites: bool,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<RemoveUserFromWorkspaceRequest>::builder()
				.path(RemoveUserFromWorkspacePath {
					workspace_id,
					user_id,
				})
				.headers(RemoveUserFromWorkspaceRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.query(RemoveUserFromWorkspaceQuery { cancel_invites })
				.build(),
		)
		.await
}

/// List the invites sent to the given user.
async fn list_own_invites(setup: &TestSetup, token: &BearerToken) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListUserWorkspaceInvitesRequest>::builder()
				.headers(ListUserWorkspaceInvitesRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// The invites sent to the given user that they can still accept.
async fn own_invites(setup: &TestSetup, token: &BearerToken) -> Vec<WithId<UserWorkspaceInvite>> {
	list_own_invites(setup, token)
		.await
		.json::<ApiSuccessResponseBody<ListUserWorkspaceInvitesResponse>>()
		.response
		.invites
}

/// How many invite emails are queued for an address.
async fn queued_invite_emails(setup: &TestSetup, email: &str) -> i64 {
	sqlx::query_scalar::<_, i64>(
		r#"
		SELECT
			COUNT(*)
		FROM
			apalis.jobs
		WHERE
			CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,type}' = 'workspaceInvite' AND
			LOWER(CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,to}') = LOWER($1);
		"#,
	)
	.bind(email)
	.fetch_one(setup.database())
	.await
	.expect("queued email query")
}

/// Who is told that the invited address joined a workspace, paired with the
/// workspace and the name of the member that the email gives.
async fn queued_invite_accepted_emails(
	setup: &TestSetup,
	email: &str,
) -> Vec<(String, String, String)> {
	sqlx::query_as::<_, (String, String, String)>(
		r#"
		SELECT
			CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,to}',
			CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,data,workspaceName}',
			CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,data,memberName}'
		FROM
			apalis.jobs
		WHERE
			CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,type}' = 'workspaceInviteAccepted' AND
			LOWER(CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,data,email}') = LOWER($1);
		"#,
	)
	.bind(email)
	.fetch_all(setup.database())
	.await
	.expect("queued email query")
}

/// How many role rows an invite has.
async fn invite_role_rows(setup: &TestSetup, invite_id: Uuid) -> i64 {
	sqlx::query_scalar::<_, i64>(
		"SELECT COUNT(*) FROM workspace_user_invite_role WHERE invite_id = $1",
	)
	.bind(invite_id)
	.fetch_one(setup.database())
	.await
	.expect("invite role query")
}

/// Wait until `count` connections are blocked by the one with the given pid,
/// directly or behind another that is.
async fn wait_until_blocked(setup: &TestSetup, pid: i32, count: i64) {
	for _ in 0..500 {
		let blocked = sqlx::query_scalar::<_, i64>(
			r#"
			WITH RECURSIVE blocked AS (
				SELECT
					pid
				FROM
					pg_stat_activity
				WHERE
					$1 = ANY(pg_blocking_pids(pid))
				UNION
				SELECT
					pg_stat_activity.pid
				FROM
					pg_stat_activity
				INNER JOIN
					blocked
				ON
					blocked.pid = ANY(pg_blocking_pids(pg_stat_activity.pid))
			)
			SELECT
				COUNT(*)
			FROM
				blocked;
			"#,
		)
		.bind(pid)
		.fetch_one(setup.database())
		.await
		.expect("blocked connections query");
		if blocked >= count {
			return;
		}
		tokio::time::sleep(Duration::from_millis(20)).await;
	}

	panic!("{count} connection(s) should be blocked by `{pid}`");
}

/// Run two requests on the same invite so that they overlap: the invite stays
/// locked until `first`, and then `second`, are waiting on it.
async fn race<A, B>(
	setup: &TestSetup,
	invite_id: Uuid,
	first: impl Future<Output = A>,
	second: impl Future<Output = B>,
) -> (A, B) {
	let mut lock = setup.database().begin().await.expect("begin");
	let lock_pid = sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
		.fetch_one(&mut *lock)
		.await
		.expect("pid query");
	sqlx::query("SELECT 1 FROM workspace_user_invite WHERE id = $1 FOR UPDATE")
		.bind(invite_id)
		.fetch_one(&mut *lock)
		.await
		.expect("failed to lock the invite");

	let (first, second, ()) = tokio::join!(
		first,
		async {
			wait_until_blocked(setup, lock_pid, 1).await;
			second.await
		},
		async {
			wait_until_blocked(setup, lock_pid, 2).await;
			lock.rollback().await.expect("rollback");
		},
	);

	(first, second)
}

/// The pending invites for a workspace.
async fn list_invites(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
) -> Vec<WithId<WorkspaceInvite>> {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListWorkspaceInvitesRequest>::builder()
				.path(ListWorkspaceInvitesPath { workspace_id })
				.headers(ListWorkspaceInvitesRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListWorkspaceInvitesResponse>>()
		.response
		.invites
}

/// The set of (user_id -> role_ids) currently in a workspace.
async fn members(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
) -> BTreeMap<Uuid, Vec<RoleBindingGrant>> {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListUsersInWorkspaceRequest>::builder()
				.path(ListUsersInWorkspacePath { workspace_id })
				.headers(ListUsersInWorkspaceRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListUsersInWorkspaceResponse>>()
		.response
		.users
		.into_iter()
		.map(|member| (member.user.id, member.role_bindings))
		.collect()
}

#[tokio::test]
async fn invite_and_accept_adds_member_with_role() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_response = invite(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;
	assert_eq!(invite_response.status_code(), StatusCode::CREATED);
	let created = invite_response
		.json::<ApiSuccessResponseBody<InviteUserToWorkspaceResponse>>()
		.response;
	let invite_id = created.id.id;

	let accept_response = accept(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(accept_response.status_code(), StatusCode::ACCEPTED);
	assert_eq!(
		accept_response
			.json::<ApiSuccessResponseBody<AcceptWorkspaceInviteResponse>>()
			.response
			.id
			.id,
		workspace.id
	);

	let members = members(&setup, &admin.access_token, workspace.id).await;
	assert_eq!(
		members
			.get(&invitee.user_id)
			.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
		Some(vec![role.id]),
		"invitee should be a member with the invited role"
	);
}

#[tokio::test]
async fn invite_requires_modify_roles() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;

	// A role that can view but not modify roles.
	let view_role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ViewRoles)],
		)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, view_role.id)
		.await;

	let outsider = setup.create_test_user().await;
	let response = invite(
		&setup,
		&member.access_token,
		workspace.id,
		&outsider.email.clone(),
		vec![view_role.id],
	)
	.await;

	assert!(
		response.status_code().is_client_error(),
		"a member without ModifyRoles should not be able to invite"
	);
}

#[tokio::test]
async fn invite_existing_member_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	let response = invite(
		&setup,
		&admin.access_token,
		workspace.id,
		&member.email.clone(),
		vec![role.id],
	)
	.await;

	assert_eq!(response.status_code(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn invite_invalid_role_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let invitee = setup.create_test_user().await;

	// A role id that does not belong to this workspace.
	let response = invite(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![Uuid::new_v4()],
	)
	.await;

	assert!(response.status_code().is_client_error());
}

#[tokio::test]
async fn list_and_revoke_invite() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	let invites = list_invites(&setup, &admin.access_token, workspace.id).await;
	assert_eq!(invites.len(), 1);
	assert_eq!(invites[0].id, invite_id);
	assert_eq!(invites[0].data.email, invitee.email.clone());

	let revoke_response = setup
		.make_web_dashboard_call(
			ApiRequest::<RevokeWorkspaceInviteRequest>::builder()
				.path(RevokeWorkspaceInvitePath {
					workspace_id: workspace.id,
					invite_id,
				})
				.headers(RevokeWorkspaceInviteRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(revoke_response.status_code(), StatusCode::OK);

	assert!(
		list_invites(&setup, &admin.access_token, workspace.id)
			.await
			.is_empty(),
		"invite should be gone after revoke"
	);

	// A revoked invite can no longer be accepted.
	let accept_response = accept(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(accept_response.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn accept_wrong_account_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;
	let other = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	// A different logged-in user (not the invited email) cannot accept.
	let response = accept(&setup, &other.access_token, invite_id).await;
	assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn accept_expired_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	// Backdate the expiry so the invite is stale.
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' WHERE id = '{invite_id}'"
		))
		.await;

	let response = accept(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
}

/// Invite an email and return the created invite's id.
async fn invite_returning_id(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	email: &str,
	roles: Vec<Uuid>,
) -> Uuid {
	invite(setup, token, workspace_id, email, roles)
		.await
		.json::<ApiSuccessResponseBody<InviteUserToWorkspaceResponse>>()
		.response
		.id
		.id
}

#[tokio::test]
async fn invite_duplicate_email_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;
	let email = invitee.email.clone();

	let first = invite(
		&setup,
		&admin.access_token,
		workspace.id,
		&email,
		vec![role.id],
	)
	.await;
	assert_eq!(first.status_code(), StatusCode::CREATED);

	// A second invite to the same pending email is rejected.
	let second = invite(
		&setup,
		&admin.access_token,
		workspace.id,
		&email,
		vec![role.id],
	)
	.await;
	assert_eq!(second.status_code(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn update_invite_roles_works() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role_a = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let role_b = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role_a.id],
	)
	.await;

	// Swap the invited role from A to B without resending.
	let update = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateWorkspaceInviteRolesRequest>::builder()
				.path(UpdateWorkspaceInviteRolesPath {
					workspace_id: workspace.id,
					invite_id,
				})
				.headers(UpdateWorkspaceInviteRolesRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateWorkspaceInviteRolesRequest {
					roles: vec![RoleBindingGrant {
						role_id: role_b.id,
						resource_id: workspace.id,
					}],
				})
				.build(),
		)
		.await;
	assert_eq!(update.status_code(), StatusCode::OK);

	let invites = list_invites(&setup, &admin.access_token, workspace.id).await;
	assert_eq!(
		invites[0]
			.data
			.roles
			.iter()
			.map(|grant| grant.role_id)
			.collect::<Vec<_>>(),
		vec![role_b.id]
	);

	// The original link still works and grants the updated role.
	let accept_response = accept(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(accept_response.status_code(), StatusCode::ACCEPTED);

	let members = members(&setup, &admin.access_token, workspace.id).await;
	assert_eq!(
		members
			.get(&invitee.user_id)
			.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
		Some(vec![role_b.id])
	);
}

#[tokio::test]
async fn resend_invite_works() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' \
			 WHERE id = '{invite_id}'"
		))
		.await;

	let resend = resend(&setup, &admin.access_token, workspace.id, invite_id).await;
	assert_eq!(resend.status_code(), StatusCode::OK);

	// Resending extends the expiry, so the invite can be accepted again and
	// still grants its roles.
	let accept_response = accept(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(accept_response.status_code(), StatusCode::ACCEPTED);
	assert_eq!(
		members(&setup, &admin.access_token, workspace.id)
			.await
			.get(&invitee.user_id)
			.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
		Some(vec![role.id])
	);
}

#[tokio::test]
async fn preview_returns_workspace_name() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	let response = preview(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(response.status_code(), StatusCode::OK);
	assert_eq!(
		response
			.json::<ApiSuccessResponseBody<PreviewWorkspaceInviteResponse>>()
			.response
			.workspace_name,
		workspace.name,
		"preview should name the workspace being joined"
	);

	// Preview is read-only: the invite is still pending and still acceptable.
	assert_eq!(
		list_invites(&setup, &admin.access_token, workspace.id)
			.await
			.len(),
		1,
		"preview must not consume the invite"
	);
	let accept_response = accept(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(accept_response.status_code(), StatusCode::ACCEPTED);
}

#[tokio::test]
async fn unknown_invite_is_not_found() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;

	for response in [
		accept(&setup, &user.access_token, Uuid::new_v4()).await,
		preview(&setup, &user.access_token, Uuid::new_v4()).await,
	] {
		assert_eq!(
			response.json::<ApiErrorResponseBody>().error,
			ErrorType::InviteNotFound
		);
	}
}

#[tokio::test]
async fn preview_expired_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' WHERE id = '{invite_id}'"
		))
		.await;

	let response = preview(&setup, &invitee.access_token, invite_id).await;
	assert_eq!(response.status_code(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn cleanup_removes_only_long_expired_invites() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	let live = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		"live@example.com",
		vec![role.id],
	)
	.await;
	let recently_expired = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		"recent@example.com",
		vec![role.id],
	)
	.await;
	let long_expired = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		"stale@example.com",
		vec![role.id],
	)
	.await;

	// One expired yesterday (still inside the retention window, so the admin
	// can resend it) and one expired well beyond it.
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' \
			 WHERE id = '{recently_expired}'"
		))
		.await;
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '30 days' \
			 WHERE id = '{long_expired}'"
		))
		.await;

	// One that expired just as long ago, but is being resent when the cleanup
	// runs. This stands in for the resend, holding the invite the way it does.
	let resent = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		"resent@example.com",
		vec![role.id],
	)
	.await;
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '30 days' \
			 WHERE id = '{resent}'"
		))
		.await;
	let mut resend = setup.database().begin().await.expect("begin");
	let resend_pid = sqlx::query_scalar::<_, i32>("SELECT pg_backend_pid()")
		.fetch_one(&mut *resend)
		.await
		.expect("pid query");
	sqlx::query(
		"UPDATE workspace_user_invite SET expiry = NOW() + INTERVAL '7 days' WHERE id = $1",
	)
	.bind(resent)
	.execute(&mut *resend)
	.await
	.expect("failed to resend the invite");

	let (cleanup, ()) = tokio::join!(
		api::worker::cleanup_expired_invites::cleanup_expired_invites(
			Tick::new(0),
			Data::new(setup.state().clone()),
		),
		async {
			wait_until_blocked(&setup, resend_pid, 1).await;
			resend.commit().await.expect("commit");
		}
	);
	cleanup.expect("cleanup failed");

	let remaining = list_invites(&setup, &admin.access_token, workspace.id)
		.await
		.into_iter()
		.map(|invite| invite.id)
		.collect::<Vec<_>>();

	assert!(remaining.contains(&live), "a live invite must survive");
	assert!(
		remaining.contains(&recently_expired),
		"an invite inside the retention window must survive so it can be resent"
	);
	assert!(
		!remaining.contains(&long_expired),
		"a long-expired invite must be cleaned up"
	);
	assert!(
		remaining.contains(&resent) && invite_role_rows(&setup, resent).await == 1,
		"an invite resent during the cleanup must survive with its roles"
	);

	// The role rows have no ON DELETE CASCADE, so the cron has to clear them
	// itself or they leak.
	let orphaned_roles = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!(
		"SELECT COUNT(*) FROM workspace_user_invite_role WHERE invite_id = '{long_expired}'"
	)))
	.fetch_one(&setup.state().database)
	.await
	.expect("failed to count invite role rows");
	assert_eq!(orphaned_roles, 0, "invite role rows must be cleaned up too");
}

/// Someone the invite wasn't sent to only learns that it isn't theirs, whether
/// it can still be accepted or not. They get neither the workspace's name nor
/// the invited address.
#[tokio::test]
async fn invite_reveals_nothing_to_the_wrong_account() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;
	let other = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	for is_expired in [false, true] {
		if is_expired {
			setup
				.execute_sql(&format!(
					"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' \
					 WHERE id = '{invite_id}'"
				))
				.await;
		}

		for response in [
			accept(&setup, &other.access_token, invite_id).await,
			preview(&setup, &other.access_token, invite_id).await,
		] {
			assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
			let body = response.text();
			assert!(
				!body.contains(&workspace.name) && !body.contains(&invitee.email),
				"the wrong account should learn nothing about the invite, got `{body}`"
			);
			assert_eq!(
				response.json::<ApiErrorResponseBody>().error,
				ErrorType::InviteEmailMismatch,
				"an invite should look the same to the wrong account whether it expired or not"
			);
		}
	}

	// Its owner is told that it has expired.
	for response in [
		accept(&setup, &invitee.access_token, invite_id).await,
		preview(&setup, &invitee.access_token, invite_id).await,
	] {
		assert_eq!(
			response.json::<ApiErrorResponseBody>().error,
			ErrorType::InviteExpired
		);
	}
}

#[tokio::test]
async fn deleted_workspaces_are_skipped() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email.clone(),
		vec![role.id],
	)
	.await;

	setup
		.execute_sql(&format!(
			"UPDATE workspace SET deleted = NOW() WHERE id = '{}'",
			workspace.id
		))
		.await;

	for response in [
		accept(&setup, &invitee.access_token, invite_id).await,
		preview(&setup, &invitee.access_token, invite_id).await,
	] {
		assert_eq!(
			response.json::<ApiErrorResponseBody>().error,
			ErrorType::InviteNotFound
		);
	}
}

/// The accept link holds nothing that changes, so inviting and resending both
/// return the same one.
#[tokio::test]
async fn accept_url_is_stable() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let local_part = random_name(8);

	let created = invite(
		&setup,
		&admin.access_token,
		workspace.id,
		&format!("{local_part}+patr@example.com"),
		vec![role.id],
	)
	.await
	.json::<ApiSuccessResponseBody<InviteUserToWorkspaceResponse>>()
	.response;
	let invite_id = created.id.id;

	// An unescaped `+` would be read back as a space.
	assert_eq!(
		created.accept_url,
		format!(
			"https://app.patr.cloud/accept-invite?inviteId={invite_id}\
			 &email={local_part}%2Bpatr%40example.com"
		)
	);

	assert_eq!(
		resend(&setup, &admin.access_token, workspace.id, invite_id)
			.await
			.json::<ApiSuccessResponseBody<ResendWorkspaceInviteResponse>>()
			.response
			.accept_url,
		created.accept_url
	);
}

/// The list has every invite the caller can still accept, newest first, and
/// nothing else.
#[tokio::test]
async fn list_own_invites_returns_only_what_can_be_accepted() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let invitee = setup.create_test_user().await;
	let other = setup.create_test_user().await;
	setup
		.execute_sql(&format!(
			"UPDATE \"user\" SET first_name = 'Ada', last_name = 'Lovelace' WHERE id = '{}'",
			admin.user_id
		))
		.await;

	assert!(
		own_invites(&setup, &invitee.access_token).await.is_empty(),
		"nobody has invited them yet"
	);

	let mut invites = Vec::new();
	for _ in 0..6 {
		let workspace = setup.create_test_workspace(&admin.access_token).await;
		let role = setup
			.create_test_role(&admin.access_token, workspace.id)
			.await;
		let invite_id = invite_returning_id(
			&setup,
			&admin.access_token,
			workspace.id,
			&invitee.email,
			vec![role.id],
		)
		.await;
		invites.push((workspace, role, invite_id));
	}
	let [first, second, expired, revoked, accepted, deleted] = &invites[..] else {
		unreachable!("six invites were just sent");
	};

	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' WHERE id = '{}'",
			expired.2
		))
		.await;
	revoke(&setup, &admin.access_token, revoked.0.id, revoked.2)
		.await
		.assert_status_ok();
	accept(&setup, &invitee.access_token, accepted.2)
		.await
		.assert_status(StatusCode::ACCEPTED);
	setup
		.execute_sql(&format!(
			"UPDATE workspace SET deleted = NOW() WHERE id = '{}'",
			deleted.0.id
		))
		.await;

	// Someone else's invite to one of the same workspaces.
	let other_invite = invite_returning_id(
		&setup,
		&admin.access_token,
		first.0.id,
		&other.email,
		vec![first.1.id],
	)
	.await;

	assert_eq!(
		own_invites(&setup, &invitee.access_token)
			.await
			.into_iter()
			.map(|invite| (
				invite.id,
				invite.data.workspace_name,
				invite.data.inviter_name
			))
			.collect::<Vec<_>>(),
		[second, first]
			.map(|(workspace, _, invite_id)| (
				*invite_id,
				workspace.name.clone(),
				"Ada Lovelace".to_string()
			))
			.to_vec()
	);
	assert_eq!(
		own_invites(&setup, &other.access_token)
			.await
			.into_iter()
			.map(|invite| invite.id)
			.collect::<Vec<_>>(),
		vec![other_invite]
	);

	// Nothing about the workspace or the inviter beyond their names.
	let response = list_own_invites(&setup, &invitee.access_token).await;
	assert_eq!(response.status_code(), StatusCode::OK);
	assert!(
		!response.text().contains(&admin.email),
		"the inviter's email should not be returned"
	);
	for invite in response.json::<serde_json::Value>()["invites"]
		.as_array()
		.expect("invites should be a list")
	{
		assert_eq!(
			invite
				.as_object()
				.expect("an invite should be an object")
				.keys()
				.map(String::as_str)
				.collect::<BTreeSet<_>>(),
			BTreeSet::from(["id", "workspaceName", "inviterName", "expiry"])
		);
	}
}

#[tokio::test]
async fn list_own_invites_ignores_the_case_of_the_email() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET email = '{}' WHERE id = '{invite_id}'",
			invitee.email.to_uppercase()
		))
		.await;

	assert_eq!(
		own_invites(&setup, &invitee.access_token)
			.await
			.into_iter()
			.map(|invite| invite.id)
			.collect::<Vec<_>>(),
		vec![invite_id]
	);
	accept(&setup, &invitee.access_token, invite_id)
		.await
		.assert_status(StatusCode::ACCEPTED);
}

/// An invite outlives its sender's membership, and nothing says that the sender
/// has to be a user.
#[tokio::test]
async fn list_own_invites_names_any_inviter() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ModifyRoles)],
		)
		.await;
	let inviter = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&inviter.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;
	remove_member(
		&setup,
		&admin.access_token,
		workspace.id,
		inviter.user_id,
		false,
	)
	.await
	.assert_status(StatusCode::ACCEPTED);

	let service_account = setup
		.create_test_service_account(&admin.access_token, workspace.id, vec![])
		.await;
	let runner = setup
		.create_test_runner(&admin.access_token, workspace.id)
		.await;
	for (inviter_id, inviter_name) in [
		(inviter.user_id, "Test User".to_string()),
		(service_account.id, service_account.name),
		(runner.id, runner.name),
	] {
		setup
			.execute_sql(&format!(
				"UPDATE workspace_user_invite SET invited_by = '{inviter_id}' \
				 WHERE id = '{invite_id}'"
			))
			.await;

		assert_eq!(
			own_invites(&setup, &invitee.access_token)
				.await
				.into_iter()
				.map(|invite| (invite.id, invite.data.inviter_name))
				.collect::<Vec<_>>(),
			vec![(invite_id, inviter_name)]
		);
	}
}

/// Only a web login can see or accept its invites, even when the token belongs
/// to the invited user.
#[tokio::test]
async fn own_invites_only_take_web_logins() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;
	let invitee_workspace = setup.create_test_workspace(&invitee.access_token).await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;

	for token in [
		setup
			.create_test_api_token(
				&invitee.access_token,
				BTreeMap::from([(invitee_workspace.id, WorkspacePermission::SuperAdmin)]),
			)
			.await
			.token,
		setup
			.create_test_service_account(&admin.access_token, workspace.id, vec![])
			.await
			.token,
		setup
			.create_test_runner(&admin.access_token, workspace.id)
			.await
			.token,
	] {
		let token = BearerToken::from_str(&token).unwrap();

		for response in [
			list_own_invites(&setup, &token).await,
			preview(&setup, &token, invite_id).await,
			accept(&setup, &token, invite_id).await,
		] {
			assert_eq!(
				response.json::<ApiErrorResponseBody>().error,
				ErrorType::MalformedAccessToken
			);
		}

		// The host that takes these tokens doesn't have the routes at all.
		for response in [
			setup
				.make_api_call(
					ApiRequest::<ListUserWorkspaceInvitesRequest>::builder()
						.headers(ListUserWorkspaceInvitesRequestHeaders {
							authorization: token.clone(),
							user_agent: TEST_USER_AGENT,
						})
						.build(),
				)
				.await,
			setup
				.make_api_call(
					ApiRequest::<PreviewWorkspaceInviteRequest>::builder()
						.headers(PreviewWorkspaceInviteRequestHeaders {
							authorization: token.clone(),
							user_agent: TEST_USER_AGENT,
						})
						.body(PreviewWorkspaceInviteRequest { invite_id })
						.build(),
				)
				.await,
			setup
				.make_api_call(
					ApiRequest::<AcceptWorkspaceInviteRequest>::builder()
						.headers(AcceptWorkspaceInviteRequestHeaders {
							authorization: token.clone(),
							user_agent: TEST_USER_AGENT,
						})
						.body(AcceptWorkspaceInviteRequest { invite_id })
						.build(),
				)
				.await,
		] {
			assert!(
				response.status_code().is_client_error(),
				"got {}",
				response.status_code()
			);
			assert!(!response.text().contains(&workspace.name));
		}
	}

	assert_eq!(
		own_invites(&setup, &invitee.access_token).await.len(),
		1,
		"none of the tokens should have used the invite"
	);
}

/// Accepting the same invite twice at once lets the user in once, and tells the
/// other request that there's nothing left to accept.
#[tokio::test]
async fn concurrent_accepts_join_once() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;

	let (first, second) = race(
		&setup,
		invite_id,
		accept(&setup, &invitee.access_token, invite_id),
		accept(&setup, &invitee.access_token, invite_id),
	)
	.await;
	let (accepted, refused) = if first.status_code() == StatusCode::ACCEPTED {
		(first, second)
	} else {
		(second, first)
	};
	assert_eq!(accepted.status_code(), StatusCode::ACCEPTED);
	assert_eq!(
		refused.json::<ApiErrorResponseBody>().error,
		ErrorType::InviteNotFound
	);

	assert_eq!(
		members(&setup, &admin.access_token, workspace.id)
			.await
			.get(&invitee.user_id)
			.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
		Some(vec![role.id])
	);
}

/// Whichever of an accept and a revoke gets to the invite first wins. The
/// invitee is a member with their roles, or the invite is revoked and they
/// aren't a member, but never anything in between.
#[tokio::test]
async fn concurrent_accept_and_revoke_agree() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	for accept_first in [true, false] {
		let invitee = setup.create_test_user().await;
		let invite_id = invite_returning_id(
			&setup,
			&admin.access_token,
			workspace.id,
			&invitee.email,
			vec![role.id],
		)
		.await;

		let accept = accept(&setup, &invitee.access_token, invite_id);
		let revoke = revoke(&setup, &admin.access_token, workspace.id, invite_id);
		let (accepted, revoked) = if accept_first {
			race(&setup, invite_id, accept, revoke).await
		} else {
			let (revoked, accepted) = race(&setup, invite_id, revoke, accept).await;
			(accepted, revoked)
		};

		let role_ids = members(&setup, &admin.access_token, workspace.id)
			.await
			.get(&invitee.user_id)
			.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>());
		if revoked.status_code() == StatusCode::OK {
			assert_eq!(
				accepted.json::<ApiErrorResponseBody>().error,
				ErrorType::InviteNotFound
			);
			assert_eq!(
				role_ids, None,
				"nobody should get in on an invite that was revoked"
			);
		} else {
			assert_eq!(
				revoked.json::<ApiErrorResponseBody>().error,
				ErrorType::InviteNotFound
			);
			assert_eq!(accepted.status_code(), StatusCode::ACCEPTED);
			assert_eq!(role_ids, Some(vec![role.id]));
		}
	}
}

/// Accepting an invite while its roles are being changed grants either the old
/// roles or the new ones.
#[tokio::test]
async fn concurrent_accept_and_role_update_agree() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let old_role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let new_role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	for accept_first in [true, false] {
		let invitee = setup.create_test_user().await;
		let invite_id = invite_returning_id(
			&setup,
			&admin.access_token,
			workspace.id,
			&invitee.email,
			vec![old_role.id],
		)
		.await;

		let accept = accept(&setup, &invitee.access_token, invite_id);
		let update = update_roles(
			&setup,
			&admin.access_token,
			workspace.id,
			invite_id,
			new_role.id,
		);
		let (accepted, updated) = if accept_first {
			race(&setup, invite_id, accept, update).await
		} else {
			let (updated, accepted) = race(&setup, invite_id, update, accept).await;
			(accepted, updated)
		};

		assert_eq!(accepted.status_code(), StatusCode::ACCEPTED);
		let expected_role = if updated.status_code() == StatusCode::OK {
			new_role.id
		} else {
			assert_eq!(
				updated.json::<ApiErrorResponseBody>().error,
				ErrorType::InviteNotFound
			);
			old_role.id
		};
		assert_eq!(
			members(&setup, &admin.access_token, workspace.id)
				.await
				.get(&invitee.user_id)
				.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
			Some(vec![expected_role])
		);
	}
}

/// Deleting a role while an invite that grants it is being accepted leaves the
/// invitee a member without it, whichever gets there first.
#[tokio::test]
async fn concurrent_accept_and_role_deletion_agree() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let kept_role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	for accept_first in [true, false] {
		let deleted_role = setup
			.create_test_role(&admin.access_token, workspace.id)
			.await;
		let invitee = setup.create_test_user().await;
		let invite_id = invite_returning_id(
			&setup,
			&admin.access_token,
			workspace.id,
			&invitee.email,
			vec![kept_role.id, deleted_role.id],
		)
		.await;

		let accept = accept(&setup, &invitee.access_token, invite_id);
		let delete = async {
			setup
				.make_web_dashboard_call(
					ApiRequest::<DeleteRoleRequest>::builder()
						.path(DeleteRolePath {
							workspace_id: workspace.id,
							role_id: deleted_role.id,
						})
						.headers(DeleteRoleRequestHeaders {
							authorization: admin.access_token.clone(),
							user_agent: TEST_USER_AGENT,
						})
						.query(DeleteRoleQuery {
							remove_bindings: true,
						})
						.build(),
				)
				.await
		};
		let (accepted, deleted) = if accept_first {
			race(&setup, invite_id, accept, delete).await
		} else {
			let (deleted, accepted) = race(&setup, invite_id, delete, accept).await;
			(accepted, deleted)
		};

		assert_eq!(accepted.status_code(), StatusCode::ACCEPTED);
		assert_eq!(deleted.status_code(), StatusCode::ACCEPTED);
		assert_eq!(
			members(&setup, &admin.access_token, workspace.id)
				.await
				.get(&invitee.user_id)
				.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
			Some(vec![kept_role.id])
		);
	}
}

/// An invite can outlive the invitee joining some other way. Accepting it then
/// changes nothing.
#[tokio::test]
async fn accept_as_a_member_fails() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let other_role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;

	// Members can't be invited, so this goes to another address first.
	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&format!("{}@example.com", random_name(8)),
		vec![other_role.id],
	)
	.await;
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET email = '{}' WHERE id = '{invite_id}'",
			member.email
		))
		.await;

	assert_eq!(
		accept(&setup, &member.access_token, invite_id)
			.await
			.json::<ApiErrorResponseBody>()
			.error,
		ErrorType::UserAlreadyMember
	);
	assert_eq!(
		members(&setup, &admin.access_token, workspace.id)
			.await
			.get(&member.user_id)
			.map(|grants| grants.iter().map(|grant| grant.role_id).collect::<Vec<_>>()),
		Some(vec![role.id])
	);
}

/// Removing a member cancels the invites they sent only when asked to, and only
/// theirs, in that workspace.
#[tokio::test]
async fn removing_a_member_can_cancel_their_invites() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let other_workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ModifyRoles)],
		)
		.await;
	let other_role = setup
		.create_role_with_permissions(
			&admin.access_token,
			other_workspace.id,
			vec![setup.get_permission_id(Permission::ModifyRoles)],
		)
		.await;

	for cancel_invites in [false, true] {
		let inviter = setup
			.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
			.await;
		let inviters_own = invite_returning_id(
			&setup,
			&admin.access_token,
			other_workspace.id,
			&inviter.email,
			vec![other_role.id],
		)
		.await;
		accept(&setup, &inviter.access_token, inviters_own)
			.await
			.assert_status(StatusCode::ACCEPTED);

		let invitee = setup.create_test_user().await;
		let from_inviter = invite_returning_id(
			&setup,
			&inviter.access_token,
			workspace.id,
			&invitee.email,
			vec![role.id],
		)
		.await;
		let from_inviter_elsewhere = invite_returning_id(
			&setup,
			&inviter.access_token,
			other_workspace.id,
			&invitee.email,
			vec![other_role.id],
		)
		.await;
		let from_admin = invite_returning_id(
			&setup,
			&admin.access_token,
			workspace.id,
			&format!("{}@example.com", random_name(8)),
			vec![role.id],
		)
		.await;

		remove_member(
			&setup,
			&admin.access_token,
			workspace.id,
			inviter.user_id,
			cancel_invites,
		)
		.await
		.assert_status(StatusCode::ACCEPTED);

		let pending = list_invites(&setup, &admin.access_token, workspace.id)
			.await
			.into_iter()
			.map(|invite| invite.id)
			.collect::<Vec<_>>();
		assert!(pending.contains(&from_admin));
		assert_eq!(pending.contains(&from_inviter), !cancel_invites);
		assert_eq!(
			invite_role_rows(&setup, from_inviter).await,
			i64::from(!cancel_invites)
		);
		assert!(
			list_invites(&setup, &admin.access_token, other_workspace.id)
				.await
				.into_iter()
				.any(|invite| invite.id == from_inviter_elsewhere),
			"the invites they sent for another workspace should be left alone"
		);

		// They're not a member any more, so this fails and cancels nothing.
		assert_eq!(
			remove_member(
				&setup,
				&admin.access_token,
				workspace.id,
				inviter.user_id,
				true,
			)
			.await
			.json::<ApiErrorResponseBody>()
			.error,
			ErrorType::UserNotFound
		);

		let accepted = accept(&setup, &invitee.access_token, from_inviter).await;
		if cancel_invites {
			assert_eq!(
				accepted.json::<ApiErrorResponseBody>().error,
				ErrorType::InviteNotFound
			);
		} else {
			assert_eq!(accepted.status_code(), StatusCode::ACCEPTED);
		}
	}
}

/// Whoever last chose an invite's roles is the one who granted them.
#[tokio::test]
async fn updated_roles_are_granted_by_the_editor() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ModifyRoles)],
		)
		.await;
	let editor = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;
	update_roles(
		&setup,
		&editor.access_token,
		workspace.id,
		invite_id,
		role.id,
	)
	.await
	.assert_status_ok();
	accept(&setup, &invitee.access_token, invite_id)
		.await
		.assert_status(StatusCode::ACCEPTED);

	assert_eq!(
		sqlx::query_scalar::<_, Uuid>(
			r#"
			SELECT
				role_binding.created_by
			FROM
				role_binding
			INNER JOIN
				workspace_user
			ON
				workspace_user.actor_id = role_binding.actor_id
			WHERE
				workspace_user.workspace_id = $1 AND
				workspace_user.user_id = $2;
			"#,
		)
		.bind(workspace.id)
		.bind(invitee.user_id)
		.fetch_all(setup.database())
		.await
		.expect("role binding query"),
		vec![editor.user_id]
	);
}

/// An invite that's gone can't be resent, so nobody is emailed a link that
/// doesn't work.
#[tokio::test]
async fn resend_after_revoke_sends_nothing() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;

	for is_concurrent in [false, true] {
		let email = format!("{}@example.com", random_name(8));
		let invite_id = invite_returning_id(
			&setup,
			&admin.access_token,
			workspace.id,
			&email,
			vec![role.id],
		)
		.await;
		assert_eq!(queued_invite_emails(&setup, &email).await, 1);

		let revoke = revoke(&setup, &admin.access_token, workspace.id, invite_id);
		let resend = resend(&setup, &admin.access_token, workspace.id, invite_id);
		let (revoked, resent) = if is_concurrent {
			race(&setup, invite_id, revoke, resend).await
		} else {
			(revoke.await, resend.await)
		};

		assert_eq!(revoked.status_code(), StatusCode::OK);
		assert_eq!(
			resent.json::<ApiErrorResponseBody>().error,
			ErrorType::InviteNotFound
		);
		assert_eq!(queued_invite_emails(&setup, &email).await, 1);
	}
}

/// Someone who was already logged in has their permissions cached from before
/// they joined, which must not keep them out of the workspace.
#[tokio::test]
async fn joining_takes_effect_on_an_existing_login() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;
	let list_workspace_invites = || {
		setup.make_web_dashboard_call(
			ApiRequest::<ListWorkspaceInvitesRequest>::builder()
				.path(ListWorkspaceInvitesPath {
					workspace_id: workspace.id,
				})
				.headers(ListWorkspaceInvitesRequestHeaders {
					authorization: invitee.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
	};

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;

	assert!(
		list_workspace_invites()
			.await
			.status_code()
			.is_client_error(),
		"they shouldn't have access before joining"
	);
	accept(&setup, &invitee.access_token, invite_id)
		.await
		.assert_status(StatusCode::ACCEPTED);
	assert_eq!(
		list_workspace_invites().await.status_code(),
		StatusCode::OK,
		"they should have the invited role as soon as they've joined"
	);
}

/// The invite email names the address that has to accept it, whether it's the
/// first one or a resent one.
#[tokio::test]
async fn invite_emails_name_the_invited_address() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let email = format!("{}+work@example.com", random_name(8).to_lowercase());

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&email,
		vec![role.id],
	)
	.await;
	resend(&setup, &admin.access_token, workspace.id, invite_id)
		.await
		.assert_status_ok();

	assert_eq!(
		sqlx::query_as::<_, (String, String)>(
			r#"
			SELECT
				CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,data,email}',
				CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,data,expiry}'
			FROM
				apalis.jobs
			WHERE
				CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,type}' = 'workspaceInvite' AND
				CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,to}' = $1;
			"#,
		)
		.bind(&email)
		.fetch_all(setup.database())
		.await
		.expect("queued email query"),
		vec![(email.clone(), "604800.000000000".to_string()); 2]
	);
}

/// The owner of a workspace isn't one of its members, but still hears about who
/// joined it.
#[tokio::test]
async fn accepting_emails_the_owner_who_invited() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let invitee = setup.create_test_user().await;

	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;
	accept(&setup, &invitee.access_token, invite_id)
		.await
		.assert_status(StatusCode::ACCEPTED);

	assert_eq!(
		queued_invite_accepted_emails(&setup, &invitee.email).await,
		vec![(admin.email, workspace.name, "Test User".to_string())]
	);
}

/// A member who invited someone is told that they joined, and the owner isn't.
/// Once they've left the workspace, nobody is.
#[tokio::test]
async fn accepting_emails_the_inviter_only_while_they_are_a_member() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_role_with_permissions(
			&admin.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::ModifyRoles)],
		)
		.await;

	for has_left in [false, true] {
		let inviter = setup
			.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
			.await;
		let invitee = setup.create_test_user().await;
		let invite_id = invite_returning_id(
			&setup,
			&inviter.access_token,
			workspace.id,
			&invitee.email,
			vec![role.id],
		)
		.await;

		if has_left {
			remove_member(
				&setup,
				&admin.access_token,
				workspace.id,
				inviter.user_id,
				false,
			)
			.await
			.assert_status(StatusCode::ACCEPTED);
		}
		accept(&setup, &invitee.access_token, invite_id)
			.await
			.assert_status(StatusCode::ACCEPTED);

		assert_eq!(
			queued_invite_accepted_emails(&setup, &invitee.email).await,
			if has_left {
				vec![]
			} else {
				vec![(
					inviter.email,
					workspace.name.clone(),
					"Test User".to_string(),
				)]
			}
		);
	}
}

/// Nobody is told that someone joined when they didn't.
#[tokio::test]
async fn a_failed_accept_emails_nobody() {
	let setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&admin.access_token, workspace.id, role.id)
		.await;
	let invitee = setup.create_test_user().await;
	let invite_id = invite_returning_id(
		&setup,
		&admin.access_token,
		workspace.id,
		&invitee.email,
		vec![role.id],
	)
	.await;

	assert_eq!(
		accept(&setup, &member.access_token, invite_id)
			.await
			.json::<ApiErrorResponseBody>()
			.error,
		ErrorType::InviteEmailMismatch
	);

	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 day' WHERE id = '{invite_id}'"
		))
		.await;
	assert_eq!(
		accept(&setup, &invitee.access_token, invite_id)
			.await
			.json::<ApiErrorResponseBody>()
			.error,
		ErrorType::InviteExpired
	);

	// Already a member, under the address that the invite is for.
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET email = '{}', expiry = NOW() + INTERVAL '1 day' \
			 WHERE id = '{invite_id}'",
			member.email
		))
		.await;
	assert_eq!(
		accept(&setup, &member.access_token, invite_id)
			.await
			.json::<ApiErrorResponseBody>()
			.error,
		ErrorType::UserAlreadyMember
	);

	assert_eq!(
		queued_invite_accepted_emails(&setup, &invitee.email).await,
		vec![]
	);
	assert_eq!(
		queued_invite_accepted_emails(&setup, &member.email)
			.await
			.len(),
		1,
		"only the invite that made them a member should have sent one"
	);
}
