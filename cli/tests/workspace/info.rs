//! `patr workspace info`, and through it how every command that works on a
//! workspace finds the one to work on.

use super::*;
use crate::terminal::{Key, Terminal};

#[tokio::test]
async fn prints_the_workspace_the_saved_login_is_in() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let output = setup::run(setup::state(ids.current), &["workspace", "info"])
		.await
		.expect("workspace info failed");

	for shown in [setup::WORKSPACE_NAME, &ids.current.to_string()] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["name"], setup::WORKSPACE_NAME);
	assert!(
		routes(server)
			.await
			.iter()
			.all(|route| *route == format!("GET /workspace/{}", ids.current))
	);
}

#[tokio::test]
async fn takes_another_workspace_by_id() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "info", "-w", &ids.other.to_string()],
	)
	.await
	.expect("workspace info failed");

	assert_eq!(output.json["name"], OTHER_NAME);
	assert!(
		routes(server)
			.await
			.iter()
			.all(|route| *route == format!("GET /workspace/{}", ids.other))
	);
}

#[tokio::test]
async fn takes_another_workspace_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "info", "-w", OTHER_NAME],
	)
	.await
	.expect("workspace info failed");

	assert_eq!(output.json["id"], ids.other.to_string());
	assert_eq!(
		routes(server).await,
		[
			"GET /user/workspaces".to_string(),
			format!("GET /workspace/{}", ids.other),
		]
	);
}

#[tokio::test]
async fn a_name_that_is_no_workspace_is_not_found() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;

	let result = setup::run(
		setup::state(ids.current),
		&["workspace", "info", "-w", "no-such-workspace"],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::NotFound { kind, name })
				if kind == "workspace" && name == "no-such-workspace"
		),
		"{result:?}"
	);
}

/// The saved workspace is the saved login's, so a token that was given
/// doesn't go with it.
#[tokio::test]
async fn a_token_given_does_not_use_the_saved_workspace() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let result = setup::run_unattended(
		setup::state(ids.current),
		&["workspace", "info", "--token", "patrv1.given-token"],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|flag| flag.flag.as_str()).eq(["--workspace"])
		),
		"{result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}

#[tokio::test]
async fn a_service_account_token_needs_the_id_of_the_workspace() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let error = setup::run(
		setup::state(ids.current),
		&[
			"workspace",
			"info",
			"--token",
			"patr_sa_service-account-token",
			"-w",
			OTHER_NAME,
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		"--workspace: a service account token needs the workspace's ID, not its name"
	);
	assert!(setup::requests(server).await.is_empty());
}

/// On a terminal, someone who is logged in without a workspace picks one of
/// theirs from a list.
#[tokio::test]
async fn asks_which_workspace_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;

	let mut terminal = Terminal::run(
		AppState {
			servers: vec![Server {
				instance: Instance::Cloud,
				token: "patrv1.test-token".parse().unwrap(),
				current_workspace: None,
			}],
			..Default::default()
		},
		&["workspace", "info"],
	);
	let shown = terminal
		.sees("Select a workspace")
		.sees(OTHER_NAME)
		.presses(Key::Down)
		.presses(Key::Enter)
		.ends();

	assert!(shown.contains(&ids.other.to_string()), "{shown}");
	assert_eq!(
		routes(server).await,
		[
			"GET /user/workspaces".to_string(),
			format!("GET /workspace/{}", ids.other),
		]
	);
}

/// Someone who is in no workspace has none to pick, so they are told where to
/// get one.
#[tokio::test]
async fn says_where_to_get_a_workspace_on_a_terminal() {
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path("/user/workspaces"))
		.respond_with(setup::success(ListUserWorkspacesResponse {
			workspaces: vec![],
		}))
		.mount(server)
		.await;

	let shown = Terminal::run(
		AppState {
			servers: vec![Server {
				instance: Instance::Cloud,
				token: "patrv1.test-token".parse().unwrap(),
				current_workspace: None,
			}],
			..Default::default()
		},
		&["workspace", "info"],
	)
	.ends();

	assert!(
		shown.contains(&format!(
			"user is not in any workspace. Join or create one in the dashboard at {}",
			Instance::Cloud.dashboard()
		)),
		"{shown}"
	);
	assert_eq!(routes(server).await, ["GET /user/workspaces"]);
}

/// On a self-hosted server, that is its own dashboard.
#[tokio::test]
async fn says_where_to_get_a_workspace_of_a_server_on_a_terminal() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::mount_self_hosted(
		server,
		"/user/workspaces",
		ListUserWorkspacesResponse { workspaces: vec![] },
	)
	.await;

	let shown = Terminal::run(
		AppState {
			servers: vec![Server {
				instance: setup::self_hosted(),
				token: "patrv1.test-token".parse().unwrap(),
				current_workspace: None,
			}],
			..Default::default()
		},
		&["workspace", "info"],
	)
	.ends();

	assert!(
		shown.contains(&format!(
			"user is not in any workspace. Join or create one in the dashboard at {address}"
		)),
		"{shown}"
	);
	assert_eq!(routes(server).await, ["GET /api/user/workspaces"]);
}
