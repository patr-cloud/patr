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
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState {
				auth: AuthState::LoggedIn {
					token,
					current_workspace: Some(workspace),
				},
				..
			}) if token.0.token() == "patrv1.test-token" && workspace == ids.other
		),
		"the workspace wasn't saved: {:?}",
		setup::saved_state()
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

/// The saved login is for the server it was saved with, so a workspace of
/// another server is never saved into it.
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
		matches!(&result, Err(AppError::LoggedInElsewhere { .. })),
		"{result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
	assert!(setup::saved_state().is_none());
}
