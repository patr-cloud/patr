use std::time::Duration;

use apalis::prelude::Data;
use apalis_cron::Tick;
use axum_test::TestResponse;
use models::{
	ApiErrorResponseBody,
	api::{SignUpMode, auth::*, user::*, workspace::rbac::user::*},
};
use sqlx::postgres::PgPoolOptions;

use crate::prelude::*;

/// Start a sign-up, returning the raw response.
async fn sign_up(setup: &TestSetup, email: &str, first_name: &str) -> TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<CreateAccountRequest>::builder()
				.headers(CreateAccountRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateAccountRequest {
					email: email.to_string(),
					first_name: first_name.to_string(),
					last_name: "User".to_string(),
					cf_turnstile_token: "1x00000000000000000000AA".to_string(),
				})
				.build(),
		)
		.await
}

/// Complete a sign-up, returning the raw response.
async fn join(setup: &TestSetup, email: &str, otp: &str, password: &str) -> TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<CompleteSignUpRequest>::builder()
				.headers(CompleteSignUpRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(CompleteSignUpRequest {
					email: email.to_string(),
					verification_token: otp.to_string(),
					password: password.to_string(),
					cf_turnstile_token: "1x00000000000000000000AA".to_string(),
				})
				.build(),
		)
		.await
}

/// Resend the OTP of a sign-up, asserting the response that is always the same.
async fn resend_otp(setup: &TestSetup, email: &str) {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ResendOtpRequest>::builder()
				.headers(ResendOtpRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(ResendOtpRequest {
					email: email.to_string(),
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(ResendOtpResponse));
}

/// Attempt to log in, returning the raw response.
async fn login(setup: &TestSetup, email: &str, password: &str) -> TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<LoginRequest>::builder()
				.headers(LoginRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(LoginRequest {
					email: email.to_string(),
					password: password.to_string(),
					mfa_otp: None,
					cf_turnstile_token: "1x00000000000000000000AA".to_string(),
				})
				.build(),
		)
		.await
}

/// The error type a failed request returned.
fn error_of(response: &TestResponse) -> ErrorType {
	response.json::<ApiErrorResponseBody>().error
}

/// How many OTP emails are queued for an address.
async fn queued_otp_emails(setup: &TestSetup, email: &str) -> i64 {
	sqlx::query_scalar::<_, i64>(
		r#"
		SELECT
			COUNT(*)
		FROM
			apalis.jobs
		WHERE
			CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,type}' = 'userSignUp' AND
			LOWER(CONVERT_FROM(job, 'UTF8')::JSONB #>> '{data,to}') = LOWER($1);
		"#,
	)
	.bind(email)
	.fetch_one(setup.database())
	.await
	.expect("queued email query")
}

/// The OTP hash of the pending sign-up for an address, if there is one.
async fn pending_otp_hash(setup: &TestSetup, email: &str) -> Option<String> {
	sqlx::query_scalar::<_, String>("SELECT otp_hash FROM user_to_sign_up WHERE email = $1::CITEXT")
		.bind(email)
		.fetch_optional(setup.database())
		.await
		.expect("pending sign-up query")
}

/// How many accounts there are for an address.
async fn accounts(setup: &TestSetup, email: &str) -> i64 {
	sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM \"user\" WHERE email = $1::CITEXT")
		.bind(email)
		.fetch_one(setup.database())
		.await
		.expect("account query")
}

/// Move the last OTP email of a pending sign-up back until another can be sent.
async fn end_otp_cooldown(setup: &TestSetup, email: &str) {
	setup
		.execute_sql(&format!(
			"UPDATE user_to_sign_up SET otp_expiry = otp_expiry - INTERVAL '{} seconds' \
			 WHERE email = '{email}'",
			constants::SIGN_UP_OTP_COOLDOWN.whole_seconds()
		))
		.await;
}

/// The invites an admin sends from their workspace.
struct Inviter {
	admin: TestUser,
	workspace: TestWorkspace,
	role: TestRole,
}

impl Inviter {
	/// Create an admin with a workspace to invite people to. The instance has to
	/// be open for this.
	async fn new(setup: &TestSetup) -> Self {
		let admin = setup.create_test_user().await;
		let workspace = setup.create_test_workspace(&admin.access_token).await;
		let role = setup
			.create_test_role(&admin.access_token, workspace.id)
			.await;

		Self {
			admin,
			workspace,
			role,
		}
	}

	/// Invite an address, returning the ID of the invite.
	async fn invite(&self, setup: &TestSetup, email: &str) -> Uuid {
		setup
			.make_web_dashboard_call(
				ApiRequest::<InviteUserToWorkspaceRequest>::builder()
					.path(InviteUserToWorkspacePath {
						workspace_id: self.workspace.id,
					})
					.headers(InviteUserToWorkspaceRequestHeaders {
						authorization: self.admin.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.body(InviteUserToWorkspaceRequest {
						email: email.to_string(),
						roles: vec![RoleBindingGrant {
							role_id: self.role.id,
							resource_id: self.workspace.id,
						}],
					})
					.build(),
			)
			.await
			.json::<ApiSuccessResponseBody<InviteUserToWorkspaceResponse>>()
			.response
			.id
			.id
	}

	/// Revoke an invite.
	async fn revoke(&self, setup: &TestSetup, invite_id: Uuid) {
		setup
			.make_web_dashboard_call(
				ApiRequest::<RevokeWorkspaceInviteRequest>::builder()
					.path(RevokeWorkspaceInvitePath {
						workspace_id: self.workspace.id,
						invite_id,
					})
					.headers(RevokeWorkspaceInviteRequestHeaders {
						authorization: self.admin.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await
			.assert_json(&ApiSuccessResponseBody::new(RevokeWorkspaceInviteResponse));
	}
}

/// Make an invite expire a minute ago.
async fn expire_invite(setup: &TestSetup, invite_id: Uuid) {
	setup
		.execute_sql(&format!(
			"UPDATE workspace_user_invite SET expiry = NOW() - INTERVAL '1 minute' \
			 WHERE id = '{invite_id}'"
		))
		.await;
}

// ---------------------------------------------------------------------------
// Invite-only sign-ups
// ---------------------------------------------------------------------------

/// Without a live invite, a sign-up is refused before anything is stored or
/// sent. It doesn't matter whether there never was one, or whether it expired.
#[tokio::test]
async fn invite_only_refuses_a_sign_up_without_a_live_invite() {
	let mut setup = setup().await.expect("failed to setup test server");
	let inviter = Inviter::new(&setup).await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	let uninvited = format!("{}@example.com", random_name(8));
	let expired = format!("{}@example.com", random_name(8));
	let invite_id = inviter.invite(&setup, &expired).await;
	expire_invite(&setup, invite_id).await;

	for email in [uninvited, expired] {
		let response = sign_up(&setup, &email, "Test").await;

		assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
		assert_eq!(error_of(&response), ErrorType::InviteRequired);
		assert_eq!(pending_otp_hash(&setup, &email).await, None);
		assert_eq!(queued_otp_emails(&setup, &email).await, 0);
	}
}

/// With a live invite, the whole sign-up goes through, however the address is
/// cased. It doesn't join the workspace by itself.
#[tokio::test]
async fn invite_only_allows_a_sign_up_with_a_live_invite() {
	let mut setup = setup().await.expect("failed to setup test server");
	let inviter = Inviter::new(&setup).await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	let email = format!("{}@example.com", random_name(8));
	inviter.invite(&setup, &email).await;
	let password = random_password();

	sign_up(&setup, &email.to_uppercase(), "Test")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	assert_eq!(queued_otp_emails(&setup, &email).await, 1);

	let response = join(&setup, &email, "000000", &password).await;
	assert_eq!(response.status_code(), StatusCode::ACCEPTED);
	setup.login_test_user(&email, &password).await;

	let access_token = response
		.json::<ApiSuccessResponseBody<CompleteSignUpResponse>>()
		.response
		.access_token;
	let workspaces = setup
		.make_web_dashboard_call(
			ApiRequest::<ListUserWorkspacesRequest>::builder()
				.headers(ListUserWorkspacesRequestHeaders {
					authorization: BearerToken::from_str(&access_token).unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListUserWorkspacesResponse>>()
		.response
		.workspaces;
	assert!(
		workspaces.is_empty(),
		"signing up should not accept the invite"
	);
}

/// Postgres lowercases `İ` to a plain `i`, but mail to the two domains goes to
/// different places, so an invite for one mustn't let the other in.
#[tokio::test]
async fn invite_only_refuses_a_look_alike_of_an_invited_email() {
	let mut setup = setup().await.expect("failed to setup test server");
	let inviter = Inviter::new(&setup).await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	let local_part = random_name(8);
	inviter
		.invite(&setup, &format!("{local_part}@initech.com"))
		.await;
	let look_alike = format!("{local_part}@İnitech.com");

	assert_eq!(
		error_of(&sign_up(&setup, &look_alike, "Test").await),
		ErrorType::InviteRequired
	);
	assert_eq!(pending_otp_hash(&setup, &look_alike).await, None);
	assert_eq!(queued_otp_emails(&setup, &look_alike).await, 0);
}

/// An invite that is gone by the time the OTP is entered no longer allows the
/// sign-up, and a new one lets the user finish the same sign-up.
#[tokio::test]
async fn invite_only_checks_the_invite_again_with_the_otp() {
	let mut setup = setup().await.expect("failed to setup test server");
	let inviter = Inviter::new(&setup).await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	for is_revoked in [true, false] {
		let email = format!("{}@example.com", random_name(8));
		let password = random_password();
		let invite_id = inviter.invite(&setup, &email).await;
		sign_up(&setup, &email, "Test")
			.await
			.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));

		if is_revoked {
			inviter.revoke(&setup, invite_id).await;
		} else {
			expire_invite(&setup, invite_id).await;
		}

		// Someone who doesn't have the OTP isn't told about the invite.
		assert_eq!(
			error_of(&join(&setup, &email, "999999", &password).await),
			ErrorType::UserNotFound
		);

		let response = join(&setup, &email, "000000", &password).await;
		assert_eq!(response.status_code(), StatusCode::FORBIDDEN);
		assert_eq!(error_of(&response), ErrorType::InviteRequired);
		assert_eq!(
			accounts(&setup, &email).await,
			0,
			"a refused sign-up should not create an account"
		);

		if is_revoked {
			inviter.invite(&setup, &email).await;
		} else {
			setup
				.execute_sql(&format!(
					"UPDATE workspace_user_invite SET expiry = NOW() + INTERVAL '1 day' \
					 WHERE id = '{invite_id}'"
				))
				.await;
		}

		assert_eq!(
			join(&setup, &email, "000000", &password)
				.await
				.status_code(),
			StatusCode::ACCEPTED,
			"the same sign-up should go through once there is an invite again"
		);
	}
}

/// Completing a sign-up that was never started doesn't give away that the
/// instance needs an invite, or whether the address has one.
#[tokio::test]
async fn invite_only_join_without_a_pending_sign_up_is_not_found() {
	let mut setup = setup().await.expect("failed to setup test server");
	let inviter = Inviter::new(&setup).await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	let uninvited = format!("{}@example.com", random_name(8));
	let invited = format!("{}@example.com", random_name(8));
	inviter.invite(&setup, &invited).await;

	for email in [uninvited, invited] {
		assert_eq!(
			error_of(&join(&setup, &email, "000000", &random_password()).await),
			ErrorType::UserNotFound
		);
	}
}

/// Without a live invite, a resend answers as it always does but leaves the OTP
/// alone and sends nothing.
#[tokio::test]
async fn invite_only_resend_otp_is_silent_without_a_live_invite() {
	let mut setup = setup().await.expect("failed to setup test server");
	let inviter = Inviter::new(&setup).await;
	setup.set_sign_up_mode(SignUpMode::InviteOnly).await;

	let email = format!("{}@example.com", random_name(8));
	let invite_id = inviter.invite(&setup, &email).await;
	sign_up(&setup, &email, "Test")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	end_otp_cooldown(&setup, &email).await;
	let otp_hash = pending_otp_hash(&setup, &email).await;

	expire_invite(&setup, invite_id).await;
	resend_otp(&setup, &email).await;
	assert_eq!(queued_otp_emails(&setup, &email).await, 1);
	assert_eq!(pending_otp_hash(&setup, &email).await, otp_hash);

	inviter.revoke(&setup, invite_id).await;
	resend_otp(&setup, &email).await;
	assert_eq!(queued_otp_emails(&setup, &email).await, 1);
	assert_eq!(pending_otp_hash(&setup, &email).await, otp_hash);

	inviter.invite(&setup, &email).await;
	resend_otp(&setup, &email.to_uppercase()).await;
	assert_eq!(queued_otp_emails(&setup, &email).await, 2);
	assert_ne!(pending_otp_hash(&setup, &email).await, otp_hash);
}

// ---------------------------------------------------------------------------
// The password comes with the OTP
// ---------------------------------------------------------------------------

/// Someone who signs up with another person's address gains nothing from it.
/// The account gets the password that comes with the OTP, which only the owner
/// of the address can send.
#[tokio::test]
async fn signing_up_with_someone_elses_email_does_not_take_it_over() {
	let setup = setup().await.expect("failed to setup test server");
	let email = format!("{}@example.com", random_name(8));
	let attacker_password = random_password();
	let owner_password = random_password();

	// An older dashboard still sends a password here. It must be ignored.
	setup
		.make_web_dashboard_raw_call(
			ApiRequest::<CreateAccountRequest>::builder()
				.headers(CreateAccountRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateAccountRequest {
					email: email.clone(),
					first_name: "Attacker".to_string(),
					last_name: "User".to_string(),
					cf_turnstile_token: "1x00000000000000000000AA".to_string(),
				})
				.build(),
			serde_json::json!({
				"email": email,
				"password": attacker_password,
				"firstName": "Attacker",
				"lastName": "User",
				"cfTurnstileToken": "1x00000000000000000000AA",
			}),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	assert_eq!(
		error_of(&join(&setup, &email, "999999", &attacker_password).await),
		ErrorType::UserNotFound
	);

	assert_eq!(
		join(&setup, &email, "000000", &owner_password)
			.await
			.status_code(),
		StatusCode::ACCEPTED
	);

	assert_eq!(
		error_of(&login(&setup, &email, &attacker_password).await),
		ErrorType::InvalidPassword,
		"nothing the attacker entered should log in"
	);
	setup.login_test_user(&email, &owner_password).await;
}

// ---------------------------------------------------------------------------
// Signing up again
// ---------------------------------------------------------------------------

/// Signing up again replaces the pending sign-up: the names are the last ones
/// entered, and a new OTP is sent.
#[tokio::test]
async fn signing_up_again_replaces_the_pending_sign_up() {
	let setup = setup().await.expect("failed to setup test server");
	let email = format!("{}@example.com", random_name(8));

	sign_up(&setup, &email, "First")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	let first_otp_hash = pending_otp_hash(&setup, &email).await;

	end_otp_cooldown(&setup, &email).await;
	sign_up(&setup, &email, "Second")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));

	assert_eq!(queued_otp_emails(&setup, &email).await, 2);
	assert_ne!(pending_otp_hash(&setup, &email).await, first_otp_hash);

	let access_token = join(&setup, &email, "000000", &random_password())
		.await
		.json::<ApiSuccessResponseBody<CompleteSignUpResponse>>()
		.response
		.access_token;
	let user_info = setup
		.make_web_dashboard_call(
			ApiRequest::<GetUserInfoRequest>::builder()
				.headers(GetUserInfoRequestHeaders {
					authorization: BearerToken::from_str(&access_token).unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetUserInfoResponse>>()
		.response;
	assert_eq!(user_info.basic_user_info.first_name, "Second");
}

/// An address gets at most one OTP per cooldown, however it is asked for. Until
/// then, the one already sent keeps working and the response is the usual one.
#[tokio::test]
async fn otp_emails_have_a_cooldown() {
	let setup = setup().await.expect("failed to setup test server");
	let email = format!("{}@example.com", random_name(8));

	// Whichever of these gets there first sends the only email.
	let (first, second, third) = tokio::join!(
		sign_up(&setup, &email, "Test"),
		sign_up(&setup, &email, "Test"),
		sign_up(&setup, &email, "Test"),
	);
	for response in [first, second, third] {
		response.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	}
	assert_eq!(queued_otp_emails(&setup, &email).await, 1);
	let otp_hash = pending_otp_hash(&setup, &email).await;

	resend_otp(&setup, &email).await;
	sign_up(&setup, &email, "Renamed")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	assert_eq!(queued_otp_emails(&setup, &email).await, 1);
	assert_eq!(pending_otp_hash(&setup, &email).await, otp_hash);

	// Once the cooldown is over, a resend sends another, and starts it over for
	// signing up as well.
	end_otp_cooldown(&setup, &email).await;
	resend_otp(&setup, &email).await;
	sign_up(&setup, &email, "Test")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	assert_eq!(queued_otp_emails(&setup, &email).await, 2);
	assert_ne!(pending_otp_hash(&setup, &email).await, otp_hash);

	assert_eq!(
		join(&setup, &email, "000000", &random_password())
			.await
			.status_code(),
		StatusCode::ACCEPTED
	);
}

/// Signing up again must not hand out another set of guesses at the OTP.
#[tokio::test]
async fn signing_up_again_keeps_the_attempts() {
	let setup = setup().await.expect("failed to setup test server");
	let email = format!("{}@example.com", random_name(8));

	sign_up(&setup, &email, "Test")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	for _ in 0..constants::MAX_SIGN_UP_ATTEMPTS {
		assert_eq!(
			error_of(&join(&setup, &email, "999999", &random_password()).await),
			ErrorType::UserNotFound
		);
	}

	end_otp_cooldown(&setup, &email).await;
	sign_up(&setup, &email, "Test")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));
	assert_eq!(queued_otp_emails(&setup, &email).await, 2);

	assert_eq!(
		error_of(&join(&setup, &email, "000000", &random_password()).await),
		ErrorType::UserNotFound,
		"the attempts should carry over to the new OTP"
	);
}

/// Guesses sent all at once must not get past the limit on wrong OTPs.
#[tokio::test]
async fn parallel_guesses_keep_to_the_attempt_limit() {
	let setup = setup().await.expect("failed to setup test server");
	let email = format!("{}@example.com", random_name(8));

	sign_up(&setup, &email, "Test")
		.await
		.assert_json(&ApiSuccessResponseBody::new(CreateAccountResponse));

	// Each request holds a connection of its own while it counts the attempt on
	// another, so this has to stay below the size of the pool.
	let guesses = futures::future::join_all(
		(0..8).map(async |_| error_of(&join(&setup, &email, "999999", &random_password()).await)),
	)
	.await;
	assert_eq!(guesses, vec![ErrorType::UserNotFound; 8]);

	let attempts = sqlx::query_scalar::<_, i32>(
		"SELECT sign_up_attempts FROM user_to_sign_up WHERE email = $1::CITEXT",
	)
	.bind(&email)
	.fetch_one(setup.database())
	.await
	.expect("attempts query");
	assert_eq!(attempts, constants::MAX_SIGN_UP_ATTEMPTS);

	assert_eq!(
		error_of(&join(&setup, &email, "000000", &random_password()).await),
		ErrorType::UserNotFound,
		"the right OTP should not work once the attempts are used up"
	);
	assert_eq!(accounts(&setup, &email).await, 0);
}

/// The daily cron deletes the sign-ups whose OTP has expired, and unlocks the
/// ones that are still pending.
#[tokio::test]
async fn cleanup_deletes_expired_otps_and_resets_attempts() {
	let setup = setup().await.expect("failed to setup test server");

	// The cron goes over the whole of both tables, which would reset the attempts
	// of the tests running alongside this one. So it gets tables of its own.
	let schema = format!("otp_cleanup_{}", random_name(8));
	setup.execute_sql(&format!("CREATE SCHEMA {schema}")).await;
	setup
		.execute_sql(&format!(
			"CREATE TABLE {schema}.user_to_sign_up \
			 (LIKE public.user_to_sign_up INCLUDING ALL)"
		))
		.await;
	setup
		.execute_sql(&format!(
			"INSERT INTO {schema}.user_to_sign_up( \
				email, first_name, last_name, otp_hash, otp_expiry, sign_up_attempts \
			) VALUES \
				('expired@example.com', 'A', 'B', 'hash', NOW() - INTERVAL '1 minute', 5), \
				('pending@example.com', 'A', 'B', 'hash', NOW() + INTERVAL '5 minutes', 5)"
		))
		.await;

	setup
		.execute_sql(&format!(
			"CREATE TABLE {schema}.\"user\" (LIKE public.\"user\" INCLUDING ALL)"
		))
		.await;
	setup
		.execute_sql(&format!(
			"INSERT INTO {schema}.\"user\"( \
				id, password, first_name, last_name, created, email, workspace_limit, \
				password_reset_token, password_reset_token_expiry, password_reset_attempts \
			) VALUES \
				(gen_random_uuid(), 'hash', 'A', 'B', NOW(), 'expired@example.com', 1, \
					'hash', NOW() - INTERVAL '1 minute', 5), \
				(gen_random_uuid(), 'hash', 'A', 'B', NOW(), 'none@example.com', 1, \
					NULL, NULL, NULL), \
				(gen_random_uuid(), 'hash', 'A', 'B', NOW(), 'pending@example.com', 1, \
					'hash', NOW() + INTERVAL '5 minutes', 5)"
		))
		.await;

	let database = PgPoolOptions::new()
		.acquire_timeout(Duration::from_secs(10))
		.connect_with(
			(*setup.database().connect_options())
				.clone()
				.options([("search_path", format!("{schema},public"))]),
		)
		.await
		.expect("failed to connect with the schema");

	api::worker::cleanup_expired_otps::cleanup_expired_otps(
		Tick::new(0),
		Data::new(AppState {
			database: database.clone(),
			..setup.state().clone()
		}),
	)
	.await
	.expect("cleanup failed");

	let remaining = sqlx::query_as::<_, (String, i32)>(
		"SELECT email::TEXT, sign_up_attempts FROM user_to_sign_up",
	)
	.fetch_all(&database)
	.await
	.expect("remaining sign-ups query");
	assert_eq!(remaining, vec![("pending@example.com".to_string(), 0)]);

	let resets = sqlx::query_as::<_, (String, bool, bool, Option<i32>)>(
		"SELECT \
			email::TEXT, password_reset_token IS NOT NULL, \
			password_reset_token_expiry IS NOT NULL, password_reset_attempts \
		FROM \"user\" ORDER BY email",
	)
	.fetch_all(&database)
	.await
	.expect("password resets query");
	assert_eq!(
		resets,
		vec![
			("expired@example.com".to_string(), false, false, None),
			("none@example.com".to_string(), false, false, None),
			("pending@example.com".to_string(), true, true, None),
		]
	);
}
