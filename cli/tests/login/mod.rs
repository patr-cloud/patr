//! `patr login`.

use cli::prelude::*;
use models::api::{
	user::{BasicUserInfo, GetUserInfoResponse, ListUserWorkspacesResponse},
	workspace::Workspace,
};
use time::OffsetDateTime;
use wiremock::{
	Mock,
	matchers::{method, path},
};

use crate::setup;

/// The email of [`user_info`].
pub const EMAIL: &str = "ada@example.com";

/// What `GET /user` answers with for the user the tests log in as.
pub fn user_info() -> GetUserInfoResponse {
	GetUserInfoResponse {
		basic_user_info: WithId::new(
			Uuid::parse_str("000000000000000000000000000000aa").unwrap(),
			BasicUserInfo {
				first_name: "Ada".to_string(),
				last_name: "Lovelace".to_string(),
			},
		),
		created: OffsetDateTime::UNIX_EPOCH,
		email: EMAIL.to_string(),
		is_mfa_enabled: false,
	}
}

#[tokio::test]
async fn login_saves_the_token_and_the_first_workspace() {
	let first = Uuid::parse_str("00000000000000000000000000000001").unwrap();
	let second = Uuid::parse_str("00000000000000000000000000000002").unwrap();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path("/user"))
		.respond_with(setup::success(user_info()))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path("/user/workspaces"))
		.respond_with(setup::success(ListUserWorkspacesResponse {
			workspaces: [(first, "first"), (second, "second")]
				.into_iter()
				.map(|(id, name)| {
					WithId::new(
						id,
						Workspace {
							name: name.to_string(),
							super_admin_id: Uuid::nil(),
						},
					)
				})
				.collect(),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		AppState {
			target_channel: Channel::Beta,
			auth: AuthState::LoggedOut {},
		},
		&["login", "--token", "patrv1.new-token"],
	)
	.await
	.expect("the login failed");

	assert_eq!(
		output.text,
		format!("Logged in as `{EMAIL}`. Hello Ada Lovelace!")
	);
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState {
				target_channel: Channel::Beta,
				auth: AuthState::LoggedIn {
					token,
					current_workspace: Some(workspace),
					session: None,
				},
			}) if token.0.token() == "patrv1.new-token" && workspace == first
		),
		"the login wasn't saved: {:?}",
		setup::saved_state()
	);

	let requests = setup::requests(server).await;

	assert_eq!(requests.len(), 2);
	for request in requests {
		assert_eq!(
			request.headers.get("authorization").unwrap(),
			"Bearer patrv1.new-token"
		);
	}
}

#[tokio::test]
async fn login_saves_nothing_for_a_token_the_api_refuses() {
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path("/user"))
		.respond_with(setup::error(ErrorType::Unauthorized))
		.mount(server)
		.await;

	let result = setup::run(
		AppState::default(),
		&["login", "--token", "patrv1.bad-token"],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::ApiError {
				error: ErrorType::Unauthorized,
				..
			})
		),
		"the login went through: {result:?}"
	);
	assert!(setup::saved_state().is_none());
}

/// A runner's token can't log in, and is refused before anything is sent.
#[tokio::test]
async fn login_refuses_a_runner_token() {
	use clap::Parser;

	let server = setup::reset().await;

	let AppArgs { args, command } =
		AppArgs::try_parse_from(["patr", "login", "--token", "patr_rn_runner-token"])
			.expect("failed to parse args");
	let result = cli::commands::execute(command, args, AppState::default()).await;

	assert!(
		matches!(
			&result,
			Err(AppError::ParseError(message)) if message.contains("runner setup reconnect")
		),
		"a `patr_rn_` token wasn't refused: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}

/// Neither can a service account's, which only goes with `--token`.
#[tokio::test]
async fn login_refuses_a_service_account_token() {
	use clap::Parser;

	let server = setup::reset().await;

	let AppArgs { args, command } =
		AppArgs::try_parse_from(["patr", "login", "--token", "patr_sa_service-account-token"])
			.expect("failed to parse args");
	let result = cli::commands::execute(command, args, AppState::default()).await;

	assert!(
		matches!(
			&result,
			Err(AppError::ParseError(message)) if message.contains("--token")
		),
		"a `patr_sa_` token wasn't refused: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}
