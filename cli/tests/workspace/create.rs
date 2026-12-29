//! `patr workspace create`.

use super::*;
use crate::terminal::{Key, Terminal};

/// Mount `POST /workspace`, which creates the workspace named
/// [`OTHER_NAME`].
async fn mount_create(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path("/workspace"))
		.respond_with(setup::success(CreateWorkspaceResponse {
			id: WithId::from(ids.other),
		}))
		.mount(server)
		.await;
}

/// The workspace the one login in `state` is in.
fn current_workspace(state: Option<AppState>) -> Option<Uuid> {
	match state?.servers.as_slice() {
		[server] => server.current_workspace,
		_ => None,
	}
}

#[tokio::test]
async fn creates_the_workspace() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "create", OTHER_NAME, "--no-switch"],
	)
	.await
	.expect("creating the workspace failed");

	assert_eq!(
		setup::sole_body::<CreateWorkspaceRequest>(server, "POST", "/workspace")
			.await
			.name,
		OTHER_NAME
	);
	assert_eq!(
		output.text,
		format!("Workspace `{OTHER_NAME}` created with ID `{}`", ids.other)
	);
	assert_eq!(output.json["id"], ids.other.to_string());
	assert!(
		setup::saved_state().is_none(),
		"the workspace was switched to with `--no-switch`"
	);
}

#[tokio::test]
async fn switches_to_the_workspace_when_told_to() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "create", OTHER_NAME, "--switch"],
	)
	.await
	.expect("creating the workspace failed");

	assert_eq!(current_workspace(setup::saved_state()), Some(ids.other));
	assert_eq!(
		output.text,
		format!(
			"Workspace `{OTHER_NAME}` created with ID `{}`\nSwitched to workspace `{OTHER_NAME}`",
			ids.other
		)
	);
}

/// Logged in to several servers, the workspace is switched to in the login of
/// the one it was created on, and the others are left as they were.
#[tokio::test]
async fn switches_in_the_login_of_its_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	Mock::given(method("POST"))
		.and(path("/api/workspace"))
		.respond_with(setup::success(CreateWorkspaceResponse {
			id: WithId::from(ids.other),
		}))
		.mount(server)
		.await;

	setup::run(
		setup::state_on_both(ids.current, ids.current),
		&[
			"workspace",
			"create",
			OTHER_NAME,
			"--switch",
			"--server",
			&address,
		],
	)
	.await
	.expect("creating the workspace failed");

	assert_eq!(routes(server).await, ["POST /api/workspace"]);
	assert_eq!(
		current_workspaces(setup::saved_state()),
		[Some(ids.current), Some(ids.other)]
	);
}

/// Where nothing can be asked, the saved workspace is left as it is unless
/// `--switch` says otherwise.
#[tokio::test]
async fn does_not_switch_unasked_without_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	setup::run_unattended(
		setup::state(ids.current),
		&["workspace", "create", OTHER_NAME],
	)
	.await
	.expect("creating the workspace failed");

	assert!(setup::saved_state().is_none());
}

/// The workspace that is switched is the saved login's, so `--switch`
/// without one is refused before anything is created.
#[tokio::test]
async fn switch_needs_a_saved_login() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	let result = setup::run(
		AppState::default(),
		&[
			"workspace",
			"create",
			OTHER_NAME,
			"--token",
			"patrv1.given-token",
			"--switch",
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::NotLoggedIn { server, others })
				if server.is_cloud() && others.is_empty()
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}

/// Nor is it switched to a workspace of a server this machine has no login
/// for.
#[tokio::test]
async fn switch_needs_a_saved_login_for_the_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	let result = setup::run(
		setup::state(ids.current),
		&[
			"workspace",
			"create",
			OTHER_NAME,
			"--server",
			&address,
			"--token",
			"patrv1.given-token",
			"--switch",
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::NotLoggedIn { server, others })
				if *server == setup::self_hosted() && *others == [Instance::Cloud]
		),
		"{result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
	assert!(setup::saved_state().is_none());
}

/// On a terminal, the workspace is created and then the question is asked,
/// with yes as the answer Enter gives.
#[tokio::test]
async fn asks_whether_to_switch_on_a_terminal() {
	let ids = Ids::new();

	for (key, switched_to) in [(Key::Enter, ids.other), (Key::Escape, ids.current)] {
		let server = setup::reset().await;

		mount_create(server, &ids).await;

		let mut terminal = Terminal::run(
			setup::state(ids.current),
			&["workspace", "create", OTHER_NAME],
		);

		terminal
			.sees(&format!(
				"Workspace `{OTHER_NAME}` was created. Switch to it?"
			))
			.presses(key)
			.ends();

		assert_eq!(
			current_workspace(Some(terminal.saved_state())),
			Some(switched_to)
		);
		assert_eq!(routes(server).await, ["POST /workspace"]);
	}
}

#[tokio::test]
async fn stays_in_the_workspace_when_the_answer_is_no_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	let mut terminal = Terminal::run(
		setup::state(ids.current),
		&["workspace", "create", OTHER_NAME],
	);
	let shown = terminal.sees("Switch to it?").answers("n").ends();

	assert_eq!(
		current_workspace(Some(terminal.saved_state())),
		Some(ids.current)
	);
	assert!(
		shown.contains(&format!("Workspace `{OTHER_NAME}` created with ID")),
		"{shown}"
	);
	assert!(!shown.contains("Switched to"), "{shown}");
}
