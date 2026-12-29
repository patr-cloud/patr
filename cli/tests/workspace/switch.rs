//! `patr workspace switch`.

use super::*;

#[tokio::test]
async fn saves_the_workspace_it_switches_to() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "switch", OTHER_NAME],
	)
	.await
	.expect("switching workspaces failed");

	assert_eq!(output.text, format!("Switched to workspace `{OTHER_NAME}`"));

	let state = setup::saved_state().expect("the workspace wasn't saved");
	let login = state
		.server(&Instance::Cloud)
		.expect("the login to Patr Cloud is gone");

	assert_eq!(state.servers.len(), 1);
	assert_eq!(login.token.0.token(), "patrv1.test-token");
	assert_eq!(login.current_workspace, Some(ids.other));
}

/// Logged in to several servers, the workspace is saved into the login of the
/// one the command talks to, and the others are left as they were.
#[tokio::test]
async fn saves_the_workspace_into_the_login_of_its_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::run(
		setup::state_on_both(ids.current, ids.current),
		&[
			"workspace",
			"switch",
			&ids.other.to_string(),
			"--server",
			&address,
		],
	)
	.await
	.expect("switching workspaces failed");

	assert!(
		routes(server)
			.await
			.iter()
			.all(|route| *route == format!("GET /api/workspace/{}", ids.other))
	);
	assert_eq!(
		current_workspaces(setup::saved_state()),
		[Some(ids.current), Some(ids.other)]
	);
}

#[tokio::test]
async fn saves_nothing_for_a_workspace_the_api_refuses() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}", ids.other)))
		.respond_with(setup::error(ErrorType::ResourceDoesNotExist))
		.mount(server)
		.await;

	let result = setup::run(
		setup::state(ids.current),
		&["workspace", "switch", &ids.other.to_string()],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::ApiError {
				error: ErrorType::ResourceDoesNotExist,
				..
			})
		),
		"{result:?}"
	);
	assert!(setup::saved_state().is_none());
}

/// A login is for one server, so a workspace of another server is never saved
/// into it.
#[tokio::test]
async fn saves_nothing_for_a_workspace_of_another_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	let result = setup::run(
		setup::state(ids.current),
		&[
			"workspace",
			"switch",
			&ids.other.to_string(),
			"--server",
			&address,
			"--token",
			"patrv1.given-token",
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
