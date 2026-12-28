//! One user's token must be invisible to another: cross-user reads and writes
//! answer 404 rather than 403, so they leak nothing.

use std::collections::BTreeMap;

use models::{api::user::*, rbac::WorkspacePermission, utils::ListResourceQuery};

use super::call_with_token;
use crate::prelude::*;

/// One user cannot delete another user's token (404), and the victim's token
/// keeps working.
#[tokio::test]
async fn api_token_cross_user_delete_404() {
	let setup = setup().await.expect("failed to setup test server");
	let user_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&user_a.access_token).await;
	let user_b = setup.create_test_user().await;
	let token_a = setup
		.create_test_api_token(
			&user_a.access_token,
			BTreeMap::from([(ws_a.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let resp = setup
		.make_web_dashboard_call(
			ApiRequest::<RevokeApiTokenRequest>::builder()
				.path(RevokeApiTokenPath {
					token_id: token_a.id,
				})
				.headers(RevokeApiTokenRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(
		404,
		resp.status_code().as_u16(),
		"deleting another user's token should be 404"
	);

	assert!(
		call_with_token(&setup, &token_a.token)
			.await
			.status_code()
			.is_success(),
		"the victim's token should still work"
	);
}

/// One user cannot regenerate another user's token (404).
#[tokio::test]
async fn api_token_cross_user_regenerate_404() {
	let setup = setup().await.expect("failed to setup test server");
	let user_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&user_a.access_token).await;
	let user_b = setup.create_test_user().await;
	let token_a = setup
		.create_test_api_token(
			&user_a.access_token,
			BTreeMap::from([(ws_a.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let resp = setup
		.make_web_dashboard_call(
			ApiRequest::<RegenerateApiTokenRequest>::builder()
				.path(RegenerateApiTokenPath {
					token_id: token_a.id,
				})
				.headers(RegenerateApiTokenRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(
		404,
		resp.status_code().as_u16(),
		"regenerating another user's token should be 404"
	);
}

/// A PATCH targeting another user's token (IDOR) is 404 and does not wipe the
/// victim's permissions.
#[tokio::test]
async fn api_token_cross_user_patch_idor_404() {
	let setup = setup().await.expect("failed to setup test server");
	let user_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&user_a.access_token).await;
	let user_b = setup.create_test_user().await;
	let token_a = setup
		.create_test_api_token(
			&user_a.access_token,
			BTreeMap::from([(ws_a.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let resp = setup
		.make_web_dashboard_call(
			ApiRequest::<UpdateApiTokenRequest>::builder()
				.path(UpdateApiTokenPath {
					token_id: token_a.id,
				})
				.headers(UpdateApiTokenRequestHeaders {
					authorization: user_b.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(UpdateApiTokenRequest {
					token: UserApiToken {
						name: "idortoken".to_string(),
						permissions: BTreeMap::from([(ws_a.id, WorkspacePermission::SuperAdmin)]),
						token_nbf: None,
						token_exp: None,
						allowed_ips: None,
						created: time::OffsetDateTime::now_utc(),
					},
				})
				.build(),
		)
		.await;
	assert_eq!(
		404,
		resp.status_code().as_u16(),
		"PATCHing another user's token (IDOR) should be 404"
	);

	assert!(
		call_with_token(&setup, &token_a.token)
			.await
			.status_code()
			.is_success(),
		"the victim's token should still work after the IDOR attempt"
	);
}

/// `q` never finds another user's token: one matching only it finds nothing,
/// and one matching every token finds only the caller's own.
#[tokio::test]
async fn api_token_list_q_excludes_other_users_tokens() {
	let setup = setup().await.expect("failed to setup test server");
	let user_a = setup.create_test_user().await;
	let ws_a = setup.create_test_workspace(&user_a.access_token).await;
	let user_b = setup.create_test_user().await;
	let ws_b = setup.create_test_workspace(&user_b.access_token).await;
	let token_a = setup
		.create_test_api_token(
			&user_a.access_token,
			BTreeMap::from([(ws_a.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let token_b = setup
		.create_test_api_token(
			&user_b.access_token,
			BTreeMap::from([(ws_b.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	// Every test token's name starts with `t`, so `T` matches both.
	for (q, expected_ids) in [
		(token_b.name.to_uppercase(), vec![]),
		("T".to_string(), vec![token_a.id]),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListApiTokensRequest>::builder()
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: Some(q.clone()),
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListApiTokensRequestHeaders {
						authorization: user_a.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!(
			expected_ids.len().to_string(),
			response.header("x-total-count"),
			"q = {q}"
		);
		let body = response.json::<ApiSuccessResponseBody<ListApiTokensResponse>>();
		assert_eq!(
			expected_ids,
			body.response
				.tokens
				.iter()
				.map(|token| token.id)
				.collect::<Vec<_>>(),
			"q = {q}"
		);
	}
}
