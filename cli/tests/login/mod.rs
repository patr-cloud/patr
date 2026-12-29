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

use crate::{
	setup,
	terminal::{Key, Terminal},
};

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

/// The login `state` holds for `instance`.
fn saved_login<'a>(state: &'a AppState, instance: &Instance) -> &'a Server {
	state
		.server(instance)
		.unwrap_or_else(|| panic!("there is no login for {instance}: {state:?}"))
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

	let output = setup::run_unattended(
		AppState {
			target_channel: Channel::Beta,
			servers: vec![],
		},
		&["login", "--token", "patrv1.new-token"],
	)
	.await
	.expect("the login failed");

	assert_eq!(
		output.text,
		format!("Logged in as `{EMAIL}`. Hello Ada Lovelace!")
	);

	let state = setup::saved_state().expect("the login wasn't saved");
	let login = saved_login(&state, &Instance::Cloud);

	assert_eq!(state.target_channel, Channel::Beta);
	assert_eq!(state.servers.len(), 1);
	assert_eq!(login.token.0.token(), "patrv1.new-token");
	assert_eq!(login.current_workspace, Some(first));
	assert_eq!(
		setup::saved_json().unwrap()["servers"][0]["serverUrl"],
		Instance::Cloud.dashboard()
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

	let result = setup::run_unattended(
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
	let server = setup::reset().await;

	let result = setup::run_unattended(
		AppState::default(),
		&["login", "--token", "patr_rn_runner-token"],
	)
	.await;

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
	let server = setup::reset().await;

	let result = setup::run_unattended(
		AppState::default(),
		&["login", "--token", "patr_sa_service-account-token"],
	)
	.await;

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

	let state = setup::saved_state().expect("the login wasn't saved");
	let login = saved_login(&state, &setup::self_hosted());

	assert_eq!(state.servers.len(), 1);
	assert_eq!(login.token.0.token(), NEW_TOKEN);
	assert_eq!(login.current_workspace, Some(workspace));
	assert_eq!(
		setup::saved_json().unwrap()["servers"][0]["serverUrl"],
		address
	);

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

/// Without `--server` and without a terminal to ask on, the login is to Patr
/// Cloud, whatever this machine is logged in to. It is kept beside the login
/// of another server, which is left as it was.
#[tokio::test]
async fn login_without_a_server_is_to_patr_cloud_beside_another_login() {
	let server = setup::reset().await;

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "", setup::uuid(1)).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	let output = setup::run_unattended(
		setup::self_hosted_state(setup::uuid(2)),
		&["login", "--token", NEW_TOKEN],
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

	let state = setup::saved_state().expect("the login wasn't saved");
	let (cloud, other) = (
		saved_login(&state, &Instance::Cloud),
		saved_login(&state, &setup::self_hosted()),
	);

	assert_eq!(state.servers.len(), 2);
	assert_eq!(cloud.token.0.token(), NEW_TOKEN);
	assert_eq!(cloud.current_workspace, Some(setup::uuid(1)));
	assert_eq!(other.token.0.token(), "patrv1.test-token");
	assert_eq!(other.current_workspace, Some(setup::uuid(2)));
}

/// A login to a server this machine is already logged in to takes the place
/// of that one, and of no other.
#[tokio::test]
async fn login_replaces_the_login_of_the_same_server() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	setup::run(
		setup::state_on_both(setup::uuid(2), setup::uuid(3)),
		&["login", "--server", &address, "--token", NEW_TOKEN],
	)
	.await
	.expect("the login failed");

	let state = setup::saved_state().expect("the login wasn't saved");
	let (cloud, replaced) = (
		saved_login(&state, &Instance::Cloud),
		saved_login(&state, &setup::self_hosted()),
	);

	assert_eq!(state.servers.len(), 2);
	assert_eq!(replaced.token.0.token(), NEW_TOKEN);
	assert_eq!(replaced.current_workspace, Some(setup::uuid(1)));
	assert_eq!(cloud.token.0.token(), "patrv1.test-token");
	assert_eq!(cloud.current_workspace, Some(setup::uuid(2)));
}

/// `--server` with Patr Cloud's own address is a login to Patr Cloud: nothing
/// is asked of it, and its text is the one it always had.
#[tokio::test]
async fn login_to_patr_cloud_by_its_address() {
	let server = setup::reset().await;

	mount_login(server, "", setup::uuid(1)).await;

	let output = setup::run(
		AppState::default(),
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

	let state = setup::saved_state().expect("the login wasn't saved");

	assert_eq!(state.servers.len(), 1);
	assert_eq!(
		saved_login(&state, &Instance::Cloud).token.0.token(),
		NEW_TOKEN
	);
}

/// Without a terminal, a login without a token is missing it, whichever
/// server it is to.
#[tokio::test]
async fn login_needs_a_token_without_a_terminal() {
	let server = setup::reset().await;

	let result = setup::run_unattended(AppState::default(), &["login"]).await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().any(|missing| missing.flag == "--token")
		),
		"{result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
	assert!(setup::saved_state().is_none());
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

/// On a terminal, a login that doesn't name its server asks which it is, and
/// Patr Cloud is the first of the two.
#[tokio::test]
async fn asks_which_server_on_a_terminal() {
	let server = setup::reset().await;

	mount_login(server, "", setup::uuid(1)).await;

	let mut terminal = Terminal::run(AppState::default(), &["login", "--token", NEW_TOKEN]);
	let shown = terminal
		.sees("? Log in to")
		.sees("A self-hosted Patr")
		.presses(Key::Enter)
		.ends();

	assert!(
		shown.contains(&format!("Logged in as `{EMAIL}`. Hello Ada Lovelace!")),
		"{shown}"
	);
	assert_eq!(
		setup::routes(server).await,
		["GET /user", "GET /user/workspaces"]
	);

	let state = terminal.saved_state();

	assert_eq!(state.servers.len(), 1);
	assert_eq!(
		saved_login(&state, &Instance::Cloud).token.0.token(),
		NEW_TOKEN
	);
}

/// A self-hosted Patr is then asked for by its address, which is checked and
/// saved as one that `--server` names is.
#[tokio::test]
async fn asks_for_the_address_of_a_self_hosted_server_on_a_terminal() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	let mut terminal = Terminal::run(
		setup::state(setup::uuid(2)),
		&["login", "--token", NEW_TOKEN],
	);
	let shown = terminal
		.sees("? Log in to")
		.sees("A self-hosted Patr")
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("? Address")
		.answers(&address)
		.ends();

	assert!(
		shown.contains(&format!(
			"Logged in to {address} as `{EMAIL}`. Hello Ada Lovelace!"
		)),
		"{shown}"
	);
	assert_eq!(
		setup::routes(server).await,
		["GET /api/info", "GET /api/user", "GET /api/user/workspaces"]
	);

	let state = terminal.saved_state();

	assert_eq!(state.servers.len(), 2);
	assert_eq!(
		saved_login(&state, &setup::self_hosted()).token.0.token(),
		NEW_TOKEN
	);
	assert_eq!(
		saved_login(&state, &Instance::Cloud).token.0.token(),
		"patrv1.test-token"
	);
}

/// An answer that isn't the address of a server is asked for again.
#[tokio::test]
async fn asks_again_for_an_address_it_cannot_read_on_a_terminal() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	let shown = Terminal::run(AppState::default(), &["login", "--token", NEW_TOKEN])
		.sees("? Log in to")
		.sees("A self-hosted Patr")
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("? Address")
		.presses(Key::Enter)
		.sees("Give only that address, such as https://patr.example.com")
		.answers(&address)
		.ends();

	assert!(
		shown.contains(&format!("Logged in to {address} as")),
		"{shown}"
	);
	assert_eq!(
		setup::routes(server).await,
		["GET /api/info", "GET /api/user", "GET /api/user/workspaces"]
	);
}

/// With `--server`, the server isn't asked for.
#[tokio::test]
async fn asks_nothing_with_a_server_and_a_token_on_a_terminal() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_login(server, "/api", setup::uuid(1)).await;

	let shown = Terminal::run(
		AppState::default(),
		&["login", "--server", &address, "--token", NEW_TOKEN],
	)
	.ends();

	assert!(!shown.contains("Log in to"), "{shown}");
	assert!(
		shown.contains(&format!("Logged in to {address} as")),
		"{shown}"
	);
	assert_eq!(
		setup::routes(server).await,
		["GET /api/info", "GET /api/user", "GET /api/user/workspaces"]
	);
}
