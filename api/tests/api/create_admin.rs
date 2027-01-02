use api::app::{
	create_admin::{CommandError, CreateAdmin, create_admin},
	reset_password::{CommandError as ResetError, ResetPassword, reset_password},
};
use axum_test::TestResponse;
use models::{
	ApiErrorResponseBody,
	api::{auth::*, user::*, workspace::rbac::role::*},
};

use crate::prelude::*;

/// The details of an admin with a random email address and password.
fn admin_details() -> CreateAdmin {
	CreateAdmin {
		email: format!("{}@example.com", random_name(8)),
		first_name: "Test".to_string(),
		last_name: "Admin".to_string(),
		password: random_password(),
		workspace_name: "main".to_string(),
	}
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

/// The access token of a login that worked.
fn access_token_of(response: &TestResponse) -> BearerToken {
	BearerToken::from_str(
		&response
			.json::<ApiSuccessResponseBody<LoginResponse>>()
			.response
			.access_token,
	)
	.unwrap()
}

/// Attempt to list the workspaces of a user, returning the raw response.
async fn list_workspaces(setup: &TestSetup, access_token: &BearerToken) -> TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListUserWorkspacesRequest>::builder()
				.headers(ListUserWorkspacesRequestHeaders {
					authorization: access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// How many actors, users, resources and workspaces there are.
async fn row_counts(setup: &TestSetup) -> (i64, i64, i64, i64) {
	sqlx::query_as(
		r#"
		SELECT
			(SELECT COUNT(*) FROM actor),
			(SELECT COUNT(*) FROM "user"),
			(SELECT COUNT(*) FROM resource),
			(SELECT COUNT(*) FROM workspace);
		"#,
	)
	.fetch_one(setup.database())
	.await
	.expect("row count query")
}

#[tokio::test]
async fn admin_can_log_in_and_owns_the_workspace() {
	let setup = setup_with_empty_database()
		.await
		.expect("failed to setup test server");
	let admin = admin_details();
	let (email, password) = (admin.email.clone(), admin.password.clone());

	create_admin(setup.state(), admin)
		.await
		.expect("failed to create the admin");

	let access_token = access_token_of(&login(&setup, &email, &password).await);

	let workspaces = list_workspaces(&setup, &access_token)
		.await
		.json::<ApiSuccessResponseBody<ListUserWorkspacesResponse>>()
		.response
		.workspaces;
	assert_eq!(1, workspaces.len());
	assert_eq!("main", workspaces[0].name);

	let user_id = setup
		.make_web_dashboard_call(
			ApiRequest::<GetUserInfoRequest>::builder()
				.headers(GetUserInfoRequestHeaders {
					authorization: access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetUserInfoResponse>>()
		.response
		.basic_user_info
		.id;
	assert_eq!(user_id, workspaces[0].super_admin_id);

	let roles = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: workspaces[0].id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					count: 50,
					page: 0,
					additional_query: (),
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: access_token,
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllRolesResponse>>()
		.response
		.roles;
	assert_eq!(28, roles.len());
	assert!(roles.iter().all(|role| role.is_immutable));
}

#[tokio::test]
async fn second_run_is_refused_and_changes_nothing() {
	let setup = setup_with_empty_database()
		.await
		.expect("failed to setup test server");

	let (first, second) = tokio::join!(
		create_admin(setup.state(), admin_details()),
		create_admin(setup.state(), admin_details()),
	);
	assert!(
		matches!(
			(&first, &second),
			(Ok(()), Err(CommandError::WorkspaceExists)) |
				(Err(CommandError::WorkspaceExists), Ok(()))
		),
		"one of two runs at once should be refused, got: {first:?} and {second:?}"
	);

	let before = row_counts(&setup).await;
	assert_eq!((1, 1, 29, 1), before);

	let result = create_admin(setup.state(), admin_details()).await;
	assert!(
		matches!(result, Err(CommandError::WorkspaceExists)),
		"a later run should be refused, got: {result:?}"
	);
	assert_eq!(before, row_counts(&setup).await);
}

#[tokio::test]
async fn existing_email_is_refused_and_changes_nothing() {
	let setup = setup_with_empty_database()
		.await
		.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let before = row_counts(&setup).await;

	let result = create_admin(
		setup.state(),
		CreateAdmin {
			email: user.email.clone(),
			..admin_details()
		},
	)
	.await;
	assert!(
		matches!(
			result,
			Err(CommandError::Other(ErrorType::EmailUnavailable))
		),
		"an email address that is taken should be refused, got: {result:?}"
	);
	assert_eq!(before, row_counts(&setup).await);

	login(&setup, &user.email, &user.password)
		.await
		.assert_status(StatusCode::ACCEPTED);
}

#[tokio::test]
async fn bad_input_writes_nothing() {
	let setup = setup_with_empty_database()
		.await
		.expect("failed to setup test server");

	for (field, admin) in [
		(
			"password",
			CreateAdmin {
				password: "password".to_string(),
				..admin_details()
			},
		),
		(
			"email",
			CreateAdmin {
				email: "not-an-email".to_string(),
				..admin_details()
			},
		),
		(
			"workspace_name",
			CreateAdmin {
				workspace_name: "not/a/name".to_string(),
				..admin_details()
			},
		),
	] {
		let result = create_admin(setup.state(), admin).await;
		assert!(
			matches!(&result, Err(CommandError::Invalid(err)) if err.field == field),
			"`{field}` should be refused, got: {result:?}"
		);
	}

	assert_eq!((0, 0, 0, 0), row_counts(&setup).await);
}

#[tokio::test]
async fn reset_password_replaces_the_password_and_logs_out() {
	let setup = setup_with_empty_database()
		.await
		.expect("failed to setup test server");
	let admin = admin_details();
	let (email, old_password) = (admin.email.clone(), admin.password.clone());
	create_admin(setup.state(), admin)
		.await
		.expect("failed to create the admin");

	let access_token = access_token_of(&login(&setup, &email, &old_password).await);
	list_workspaces(&setup, &access_token)
		.await
		.assert_status_ok();

	let new_password = random_password();
	reset_password(
		setup.state(),
		ResetPassword {
			email: email.clone(),
			password: new_password.clone(),
		},
	)
	.await
	.expect("failed to reset the password");

	assert_eq!(
		ErrorType::InvalidPassword,
		login(&setup, &email, &old_password)
			.await
			.json::<ApiErrorResponseBody>()
			.error
	);
	login(&setup, &email, &new_password)
		.await
		.assert_status(StatusCode::ACCEPTED);
	list_workspaces(&setup, &access_token)
		.await
		.assert_status_unauthorized();
}

#[tokio::test]
async fn reset_password_refuses_an_unknown_email() {
	let setup = setup().await.expect("failed to setup test server");

	let result = reset_password(
		setup.state(),
		ResetPassword {
			email: format!("{}@example.com", random_name(8)),
			password: random_password(),
		},
	)
	.await;
	assert!(
		matches!(result, Err(ResetError::Other(ErrorType::UserNotFound))),
		"an unknown email address should be refused, got: {result:?}"
	);
}
