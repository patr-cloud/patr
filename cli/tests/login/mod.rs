//! `patr login`.

use cli::prelude::*;
use models::api::{
	DeploymentType,
	user::{BasicUserInfo, GetUserInfoResponse, ListUserWorkspacesResponse},
	workspace::Workspace,
};
use time::OffsetDateTime;
use wiremock::{
	Mock,
	MockServer,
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
			instance: Instance::Cloud,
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
				instance: Instance::Cloud,
				auth: AuthState::LoggedIn {
					token,
					current_workspace: Some(workspace),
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

/// The token the tests of a login to a server log in with.
const NEW_TOKEN: &str = "patrv1.new-token";

/// Mount what a login reads under `prefix`, which is `/api` on a self-hosted
/// instance and nothing on Patr Cloud: the user, and the one workspace they
/// are in.
async fn mount_login(server: &MockServer, prefix: &str, workspace_id: Uuid) {
	Mock::given(method("GET"))
		.and(path(format!("{prefix}/user")))
		.respond_with(setup::success(user_info()))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(format!("{prefix}/user/workspaces")))
		.respond_with(setup::success(ListUserWorkspacesResponse {
			workspaces: vec![WithId::new(
				workspace_id,
				Workspace {
					name: "first".to_string(),
					super_admin_id: Uuid::nil(),
				},
			)],
		}))
		.mount(server)
		.await;
}

/// What a self-hosted instance says it is.
fn self_hosted() -> DeploymentType {
	DeploymentType::SelfHosted {
		base_domain: "patr.example.com".to_string(),
	}
}

/// `--server` is asked what it is before the token is sent to it, and is
/// saved with the login.
#[tokio::test]
async fn login_to_a_server_checks_it_and_saves_it() {
	let workspace = setup::uuid(1);
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "/api", workspace).await;

	let output = setup::run(
		AppState::default(),
		&["login", "--server", &address, "--token", NEW_TOKEN],
	)
	.await
	.expect("the login failed");

	assert_eq!(
		output.text,
		format!("Logged in to {address} as `{EMAIL}`. Hello Ada Lovelace!")
	);
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState {
				instance,
				auth: AuthState::LoggedIn {
					token,
					current_workspace: Some(current),
				},
				..
			}) if instance == setup::self_hosted()
				&& token.0.token() == NEW_TOKEN
				&& current == workspace
		),
		"the login wasn't saved: {:?}",
		setup::saved_state()
	);
	assert_eq!(setup::saved_json().unwrap()["serverUrl"], address);

	let requests = setup::requests(server).await;

	assert_eq!(
		setup::routes(server).await,
		["GET /api/info", "GET /api/user", "GET /api/user/workspaces"]
	);
	assert!(
		!requests[0].headers.contains_key("authorization"),
		"the token was sent with the question"
	);
}

/// A server that says it is Patr Cloud isn't one `--server` names, and never
/// gets the token.
#[tokio::test]
async fn login_sends_no_token_to_a_server_that_answers_as_patr_cloud() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, DeploymentType::Cloud).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	let error = setup::run(
		AppState::default(),
		&["login", "--server", &address, "--token", NEW_TOKEN],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!(
			"--server: {address} answered as Patr Cloud, not as a self-hosted server. Leave \
			 --server out to use Patr Cloud"
		)
	);
	assert_eq!(setup::routes(server).await, ["GET /api/info"]);
	assert!(setup::saved_state().is_none());
}

/// Neither does one that answers, but not as Patr does.
#[tokio::test]
async fn login_sends_no_token_to_a_server_that_is_not_patr() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_login(server, "/api", setup::uuid(1)).await;

	let error = setup::run(
		AppState::default(),
		&["login", "--server", &address, "--token", NEW_TOKEN],
	)
	.await
	.unwrap_err();

	assert!(
		error.to_string().starts_with(&format!(
			"--server: {address} didn't answer as a Patr server ("
		)),
		"{error}"
	);
	assert_eq!(setup::routes(server).await, ["GET /api/info"]);
	assert!(setup::saved_state().is_none());
}

/// A server that can't be reached is refused the same way, and saves nothing.
#[tokio::test]
async fn login_refuses_a_server_it_cannot_reach() {
	let server = setup::reset().await;

	let error = setup::run(
		AppState::default(),
		&[
			"login",
			"--server",
			"http://127.0.0.1:1",
			"--token",
			NEW_TOKEN,
		],
	)
	.await
	.unwrap_err();

	assert!(
		matches!(
			&error,
			AppError::InvalidInput(message) if message.starts_with(
				"--server: http://127.0.0.1:1 didn't answer as a Patr server ("
			)
		),
		"{error}"
	);
	assert!(setup::requests(server).await.is_empty());
	assert!(setup::saved_state().is_none());
}

/// Without `--server`, the login is to the server that was saved, which is
/// asked what it is as one that `--server` names is.
#[tokio::test]
async fn login_without_a_server_is_to_the_saved_one() {
	let server = setup::reset().await;

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	setup::run(
		AppState {
			instance: setup::self_hosted(),
			..Default::default()
		},
		&["login", "--token", NEW_TOKEN],
	)
	.await
	.expect("the login failed");

	assert_eq!(
		setup::routes(server).await,
		["GET /api/info", "GET /api/user", "GET /api/user/workspaces"]
	);
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState { instance, auth: AuthState::LoggedIn { .. }, .. })
				if instance == setup::self_hosted()
		),
		"the server wasn't kept: {:?}",
		setup::saved_state()
	);
}

/// `--server` with Patr Cloud's own address goes back to Patr Cloud: nothing
/// is asked of it, its text is the one it always had, and the saved state
/// names no server again.
#[tokio::test]
async fn login_goes_back_to_patr_cloud() {
	let server = setup::reset().await;

	mount_login(server, "", setup::uuid(1)).await;

	let output = setup::run(
		setup::self_hosted_state(setup::uuid(2)),
		&[
			"login",
			"--server",
			&Instance::Cloud.dashboard(),
			"--token",
			NEW_TOKEN,
		],
	)
	.await
	.expect("the login failed");

	assert_eq!(
		output.text,
		format!("Logged in as `{EMAIL}`. Hello Ada Lovelace!")
	);
	assert_eq!(
		setup::routes(server).await,
		["GET /user", "GET /user/workspaces"]
	);
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState {
				instance: Instance::Cloud,
				auth: AuthState::LoggedIn { token, .. },
				..
			}) if token.0.token() == NEW_TOKEN
		),
		"the login wasn't saved for Patr Cloud: {:?}",
		setup::saved_state()
	);
	assert_eq!(setup::saved_json().unwrap().get("serverUrl"), None);
}

/// A runner's token still can't log in, and what to run with it instead
/// names the server it was given for.
#[tokio::test]
async fn login_names_the_server_for_a_runner_token() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;

	let result = setup::run(
		AppState::default(),
		&[
			"login",
			"--server",
			&address,
			"--token",
			"patr_rn_runner-token",
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::ParseError(message)) if message.contains(&format!(
				"patr runner setup reconnect <runner-id> -w <workspace-id> --runner-token \
				 <token> --server {address}`"
			))
		),
		"{result:?}"
	);
	assert_eq!(setup::routes(server).await, ["GET /api/info"]);
	assert!(setup::saved_state().is_none());
}
