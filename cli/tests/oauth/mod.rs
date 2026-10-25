//! The OAuth session `patr login` leaves behind, and its renewal. The browser
//! half of the flow can't run here, so these cover everything after it.

use cli::prelude::*;
use time::OffsetDateTime;
use wiremock::{
	Mock,
	MockServer,
	ResponseTemplate,
	matchers::{body_string_contains, header, method, path},
};

use crate::{login::user_info, setup};

/// A login holding an OAuth session whose access token expires in
/// `expires_in` seconds.
fn oauth_state(expires_in: i64) -> AppState {
	AppState {
		target_channel: Channel::Alpha,
		auth: AuthState::LoggedIn {
			token: "old-access".parse::<BearerToken>().unwrap(),
			current_workspace: Some(setup::uuid(1)),
			session: Some(OAuthSession {
				refresh_token: "old-refresh".to_owned(),
				token_expiry: OffsetDateTime::now_utc().unix_timestamp() + expires_in,
			}),
		},
	}
}

/// Mounts a `/token` that trades `old-refresh` for a new pair.
async fn mount_refresh(server: &MockServer) {
	Mock::given(method("POST"))
		.and(path("/auth/oauth/token"))
		.and(body_string_contains("grant_type=refresh_token"))
		.and(body_string_contains("client_id=patr-cli"))
		.and(body_string_contains("refresh_token=old-refresh"))
		.respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
			"access_token": "new-access",
			"token_type": "Bearer",
			"expires_in": 3600,
			"refresh_token": "new-refresh",
			"scope": "openid profile email offline_access",
		})))
		.mount(server)
		.await;
}

/// Mounts `GET /user` for a request bearing exactly `token`, so a request
/// with any other token gets a 404.
async fn mount_user_info(server: &MockServer, token: &str) {
	Mock::given(method("GET"))
		.and(path("/user"))
		.and(header("authorization", format!("Bearer {token}").as_str()))
		.respond_with(setup::success(user_info()))
		.mount(server)
		.await;
}

/// The workspace and the refresh token of the login that was saved.
fn saved_session() -> (Option<Uuid>, String) {
	match setup::saved_state().map(|state| state.auth) {
		Some(AuthState::LoggedIn {
			token,
			current_workspace,
			session: Some(session),
		}) => {
			assert_eq!(token.0.token(), "new-access");
			assert!(session.token_expiry > OffsetDateTime::now_utc().unix_timestamp() + 3000);
			(current_workspace, session.refresh_token)
		}
		auth => panic!("no session was saved: {auth:?}"),
	}
}

/// An access token about to expire is renewed before the command runs, which
/// then uses the new one, and the rotated pair is saved.
#[tokio::test]
async fn an_expiring_session_is_renewed_before_the_command_runs() {
	let server = setup::reset().await;
	mount_refresh(server).await;
	mount_user_info(server, "new-access").await;

	setup::run(oauth_state(300), &["info"])
		.await
		.expect("the command failed");

	// Saving the old pair would have the next run replay a used token.
	assert_eq!(
		saved_session(),
		(Some(setup::uuid(1)), "new-refresh".to_owned())
	);
	assert_eq!(
		setup::routes(server).await,
		["POST /auth/oauth/token", "GET /user"]
	);
}

/// A session with time left isn't renewed.
#[tokio::test]
async fn a_live_session_is_not_renewed() {
	let server = setup::reset().await;
	mount_user_info(server, "old-access").await;

	setup::run(oauth_state(3600), &["info"])
		.await
		.expect("the command failed");

	assert_eq!(setup::routes(server).await, ["GET /user"]);
	assert!(setup::saved_state().is_none());
}

/// A refresh token the server rejects means the grant is gone, so the session
/// is cleared and a command that needs it fails.
#[tokio::test]
async fn a_rejected_refresh_logs_the_user_out() {
	let server = setup::reset().await;
	Mock::given(method("POST"))
		.and(path("/auth/oauth/token"))
		.respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
			"error": "invalid_grant",
			"error_description": "the grant has been revoked",
		})))
		.mount(server)
		.await;
	// So a command that wrongly carried on would succeed.
	mount_user_info(server, "old-access").await;

	let result = setup::run(oauth_state(-10), &["info"]).await;

	assert!(matches!(result, Err(AppError::NotLoggedIn)), "{result:?}");
	assert!(matches!(
		setup::saved_state(),
		Some(AppState {
			auth: AuthState::LoggedOut {},
			..
		})
	));
}

/// A server having a bad minute isn't a dead grant. The session is kept and
/// the command carries on with the token it has.
#[tokio::test]
async fn a_failed_refresh_keeps_the_session() {
	let server = setup::reset().await;
	Mock::given(method("POST"))
		.and(path("/auth/oauth/token"))
		.respond_with(ResponseTemplate::new(429).set_body_json(serde_json::json!({
			"error": "temporarily_unavailable",
			"error_description": "too many requests; slow down and try again",
		})))
		.mount(server)
		.await;
	mount_user_info(server, "old-access").await;

	setup::run(oauth_state(300), &["info"])
		.await
		.expect("the command failed");

	assert!(setup::saved_state().is_none());
}

/// `--token` leaves the saved session alone, even an expired one.
#[tokio::test]
async fn passing_a_token_skips_the_renewal() {
	let server = setup::reset().await;
	mount_user_info(server, "patrv1.ci-token").await;

	setup::run(oauth_state(-10), &["info", "--token", "patrv1.ci-token"])
		.await
		.expect("the command failed");

	assert_eq!(setup::routes(server).await, ["GET /user"]);
	assert!(setup::saved_state().is_none());
}

/// A command that saves the login itself has to save the renewed one, not the
/// one it started with.
#[tokio::test]
async fn switching_workspaces_keeps_the_renewed_session() {
	let server = setup::reset().await;
	mount_refresh(server).await;

	setup::run(
		oauth_state(300),
		&["workspace", "switch", &setup::uuid(2).to_string()],
	)
	.await
	.expect("the switch failed");

	assert_eq!(
		saved_session(),
		(Some(setup::uuid(2)), "new-refresh".to_owned())
	);
}

/// `patr logout` revokes the grant behind the session.
#[tokio::test]
async fn logging_out_revokes_the_grant() {
	let server = setup::reset().await;
	Mock::given(method("POST"))
		.and(path("/auth/oauth/revoke"))
		.and(body_string_contains("token=old-refresh"))
		.and(body_string_contains("client_id=patr-cli"))
		.respond_with(ResponseTemplate::new(200))
		.expect(1)
		.mount(server)
		.await;

	let output = setup::run(oauth_state(3600), &["logout"])
		.await
		.expect("the logout failed");

	assert_eq!(output.text, "You have been logged out.");
	assert!(matches!(
		setup::saved_state(),
		Some(AppState {
			auth: AuthState::LoggedOut {},
			..
		})
	));
	server.verify().await;
}

/// The checks between a request landing on the loopback port and a code being
/// exchanged.
mod callback {
	use cli::utils::oauth::{CallbackOutcome, interpret_callback};

	#[test]
	fn a_matching_callback_yields_its_code() {
		assert_eq!(
			interpret_callback("GET /callback?code=the-code&state=abc HTTP/1.1\r\n", "abc"),
			CallbackOutcome::Code("the-code".to_owned()),
		);
	}

	#[test]
	fn a_mismatched_or_missing_state_is_refused() {
		for line in [
			"GET /callback?code=the-code&state=nope HTTP/1.1\r\n",
			"GET /callback?code=the-code HTTP/1.1\r\n",
		] {
			let outcome = interpret_callback(line, "abc");
			assert!(matches!(outcome, CallbackOutcome::Failed(_)), "{outcome:?}");
		}
	}

	#[test]
	fn other_paths_are_ignored() {
		for line in [
			"GET /favicon.ico HTTP/1.1\r\n",
			"GET / HTTP/1.1\r\n",
			"GET /callbackery?code=x&state=abc HTTP/1.1\r\n",
			"\r\n",
		] {
			assert_eq!(
				interpret_callback(line, "abc"),
				CallbackOutcome::NotForUs,
				"`{line}` was taken for the callback"
			);
		}
	}

	#[test]
	fn a_denied_consent_carries_its_reason() {
		assert_eq!(
			interpret_callback(
				"GET /callback?error=access_denied&error_description=you+said+no&state=abc \
				 HTTP/1.1\r\n",
				"abc",
			),
			CallbackOutcome::Failed("you said no".to_owned()),
		);
	}
}

/// An OAuth access token is a long ES256 JWT, which the stored token type has
/// to take.
#[test]
fn a_real_access_token_parses() {
	let jwt = format!(
		"eyJhbGciOiJFUzI1NiIsInR5cCI6ImF0K2p3dCIsImtpZCI6IntrfSJ9.{}.{}",
		"a".repeat(400),
		"b_-9".repeat(22),
	);

	jwt.parse::<BearerToken>()
		.expect("a JWT access token should parse as a bearer token");
}
