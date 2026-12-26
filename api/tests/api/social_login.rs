use api::{
	models::social_login::{GithubSetupPayload, GithubStatePayload},
	redis::keys as redis_keys,
};
use models::{
	ApiErrorResponseBody,
	ApiSuccessResponseBody,
	api::{SignUpMode, auth::*, user::*, workspace::rbac::user::*},
	utils::Uuid,
};

use crate::prelude::*;

// ---------------------------------------------------------------------------
// POST /auth/social-login/github (initiate)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn social_login_initiate_works() {
	let setup = setup().await.expect("failed to setup test server");

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginInitiateRequest>::builder()
				.path(SocialLoginInitiatePath {
					provider: SocialLoginProvider::GitHub,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<SocialLoginInitiateResponse>>();

	let url =
		reqwest::Url::parse(&response.response.authorize_url).expect("authorize_url should parse");
	assert_eq!(url.host_str(), Some("github.com"));
	assert_eq!(url.path(), "/login/oauth/authorize");

	let pairs: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
	assert!(
		pairs.contains_key("client_id"),
		"missing client_id query param"
	);
	let state_token = pairs.get("state").expect("missing state query param");

	let stored = setup
		.get_redis_value(&redis_keys::social_login_state(
			&SocialLoginProvider::GitHub,
			state_token,
		))
		.await
		.expect("state key should exist in redis");

	let payload: GithubStatePayload =
		serde_json::from_str(&stored).expect("state payload should deserialise");
	assert!(
		matches!(payload, GithubStatePayload::Anonymous),
		"initiate should store an Anonymous state payload"
	);
}

// ---------------------------------------------------------------------------
// POST /auth/social-login/github/callback (CSRF / state validation)
//
// Both tests below short-circuit before any HTTP call to GitHub — the handler
// validates the CSRF state token against Redis first.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn social_login_callback_invalid_state() {
	let setup = setup().await.expect("failed to setup test server");

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginCallbackRequest>::builder()
				.path(SocialLoginCallbackPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginCallbackRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginCallbackRequest {
					code: "irrelevant-code".to_string(),
					// Random UUID — never written to Redis, getdel returns None.
					state: Uuid::new_v4().to_string(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for missing state, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn social_login_callback_rejects_authenticated_state() {
	let setup = setup().await.expect("failed to setup test server");

	let state_token = Uuid::new_v4().to_string();
	let payload = GithubStatePayload::Authenticated {
		user_id: Uuid::new_v4(),
	};
	setup
		.set_redis_value(
			&redis_keys::social_login_state(&SocialLoginProvider::GitHub, &state_token),
			&serde_json::to_string(&payload).unwrap(),
		)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginCallbackRequest>::builder()
				.path(SocialLoginCallbackPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginCallbackRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginCallbackRequest {
					code: "irrelevant-code".to_string(),
					state: state_token,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"auth callback should reject a Connect-variant state token, got {}",
		response.status_code()
	);
}

// ---------------------------------------------------------------------------
// POST /auth/social-login/github/setup
// ---------------------------------------------------------------------------

/// Pre-write a valid setup payload to Redis and return the setup token.
async fn seed_github_setup(setup: &TestSetup, email: &str) -> String {
	let token = Uuid::new_v4().to_string();
	let external_id = format!("gh-{}", rand::random::<u64>());
	let payload = GithubSetupPayload {
		external_id,
		email: email.to_string(),
	};
	setup
		.set_redis_value(
			&redis_keys::social_login_setup(&SocialLoginProvider::GitHub, &token),
			&serde_json::to_string(&payload).unwrap(),
		)
		.await;
	token
}

#[tokio::test]
async fn social_login_setup_invalid_token() {
	let setup = setup().await.expect("failed to setup test server");

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginSetupRequest>::builder()
				.path(SocialLoginSetupPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginSetupRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginSetupRequest {
					setup_token: Uuid::new_v4().to_string(),
					first_name: "Test".to_string(),
					last_name: "User".to_string(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for invalid setup token, got {}",
		response.status_code()
	);
}

#[tokio::test]
async fn social_login_setup_works() {
	let setup = setup().await.expect("failed to setup test server");

	let email = format!("{}@example.com", random_name(6));
	let setup_token = seed_github_setup(&setup, &email).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginSetupRequest>::builder()
				.path(SocialLoginSetupPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginSetupRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginSetupRequest {
					setup_token,
					first_name: "Octo".to_string(),
					last_name: "Cat".to_string(),
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<SocialLoginSetupResponse>>();

	assert!(
		!response.response.access_token.is_empty(),
		"setup should return an access token"
	);

	let info = setup
		.make_web_dashboard_call(
			ApiRequest::<GetUserInfoRequest>::builder()
				.headers(GetUserInfoRequestHeaders {
					authorization: BearerToken::from_str(&response.response.access_token).unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetUserInfoResponse>>();

	assert_eq!(email, info.response.email);
	assert_eq!("Octo", info.response.basic_user_info.first_name);
	assert_eq!("Cat", info.response.basic_user_info.last_name);
}

#[tokio::test]
async fn social_login_setup_token_single_use() {
	let setup = setup().await.expect("failed to setup test server");

	let email = format!("{}@example.com", random_name(6));
	let setup_token = seed_github_setup(&setup, &email).await;

	// First call succeeds.
	_ = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginSetupRequest>::builder()
				.path(SocialLoginSetupPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginSetupRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginSetupRequest {
					setup_token: setup_token.clone(),
					first_name: "Octo".to_string(),
					last_name: "Cat".to_string(),
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<SocialLoginSetupResponse>>();

	// Second call with the same token must fail — getdel made it single-use.
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginSetupRequest>::builder()
				.path(SocialLoginSetupPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginSetupRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginSetupRequest {
					setup_token,
					first_name: "Octo".to_string(),
					last_name: "Cat".to_string(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"setup token should be single-use, got {} on second call",
		response.status_code()
	);
}

#[tokio::test]
async fn social_login_setup_email_taken() {
	let setup = setup().await.expect("failed to setup test server");
	let existing = setup.create_test_user().await;

	let setup_token = seed_github_setup(&setup, &existing.email).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<SocialLoginSetupRequest>::builder()
				.path(SocialLoginSetupPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginSetupRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginSetupRequest {
					setup_token,
					first_name: "Octo".to_string(),
					last_name: "Cat".to_string(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for taken email, got {}",
		response.status_code()
	);
}

/// On an invite-only instance, a new GitHub user needs a live invite too. A
/// refusal keeps the setup token, so they can try again with the same one.
#[tokio::test]
async fn social_login_setup_needs_an_invite_when_invite_only() {
	let mut setup = setup().await.expect("failed to setup test server");
	let admin = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&admin.access_token).await;
	let role = setup
		.create_test_role(&admin.access_token, workspace.id)
		.await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	let email = format!("{}@example.com", random_name(8));
	let setup_token = seed_github_setup(&setup, &email.to_uppercase()).await;
	let complete_setup = || {
		setup.make_web_dashboard_call(
			ApiRequest::<SocialLoginSetupRequest>::builder()
				.path(SocialLoginSetupPath {
					provider: SocialLoginProvider::GitHub,
				})
				.headers(SocialLoginSetupRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(SocialLoginSetupRequest {
					setup_token: setup_token.clone(),
					first_name: "Octo".to_string(),
					last_name: "Cat".to_string(),
				})
				.build(),
		)
	};
	let accounts = || {
		sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM \"user\" WHERE email = $1::CITEXT")
			.bind(&email)
			.fetch_one(setup.database())
	};

	let response = complete_setup().await;
	assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
	assert_eq!(
		response.json::<ApiErrorResponseBody>().error,
		ErrorType::InviteRequired
	);
	assert_eq!(accounts().await.expect("account query"), 0);

	let invite_id = setup
		.make_web_dashboard_call(
			ApiRequest::<InviteUserToWorkspaceRequest>::builder()
				.path(InviteUserToWorkspacePath {
					workspace_id: workspace.id,
				})
				.headers(InviteUserToWorkspaceRequestHeaders {
					authorization: admin.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(InviteUserToWorkspaceRequest {
					email: email.clone(),
					roles: vec![RoleBindingGrant {
						role_id: role.id,
						resource_id: workspace.id,
					}],
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<InviteUserToWorkspaceResponse>>()
		.response
		.id
		.id;

	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 minute' \
			 WHERE id = '{invite_id}'"
		))
		.await;
	assert_eq!(
		complete_setup().await.json::<ApiErrorResponseBody>().error,
		ErrorType::InviteRequired,
		"an expired invite should not count"
	);
	assert_eq!(accounts().await.expect("account query"), 0);

	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() + INTERVAL '1 day' \
			 WHERE id = '{invite_id}'"
		))
		.await;
	assert_eq!(
		complete_setup().await.status_code(),
		StatusCode::ACCEPTED,
		"the setup should go through once there is a live invite"
	);
	assert_eq!(accounts().await.expect("account query"), 1);

	// Going through consumed the token.
	assert_eq!(
		complete_setup().await.json::<ApiErrorResponseBody>().error,
		ErrorType::SocialLoginFailed
	);
}
