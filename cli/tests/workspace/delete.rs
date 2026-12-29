//! `patr workspace delete`.

use super::*;

/// Mount `DELETE /workspace/{id}`.
async fn mount_delete(server: &MockServer, workspace_id: Uuid) {
	Mock::given(method("DELETE"))
		.and(path(format!("/workspace/{workspace_id}")))
		.respond_with(setup::success(DeleteWorkspaceResponse))
		.mount(server)
		.await;
}

#[tokio::test]
async fn deletes_the_workspace_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;
	mount_delete(server, ids.other).await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "delete", OTHER_NAME, "-y"],
	)
	.await
	.expect("deleting the workspace failed");

	assert_eq!(
		routes(server).await,
		[
			"GET /user/workspaces".to_string(),
			format!("GET /workspace/{}", ids.other),
			format!("DELETE /workspace/{}", ids.other),
		]
	);
	assert_eq!(
		output.text,
		format!("Deleted workspace `{OTHER_NAME}` successfully")
	);
	assert!(
		setup::saved_state().is_none(),
		"the saved login was changed for a workspace it isn't in"
	);
}

#[tokio::test]
async fn forgets_the_workspace_the_saved_login_is_in() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_delete(server, ids.current).await;

	setup::run(
		setup::state(ids.current),
		&["workspace", "delete", &ids.current.to_string(), "-y"],
	)
	.await
	.expect("deleting the workspace failed");

	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState {
				auth: AuthState::LoggedIn {
					token,
					current_workspace: None,
					session: None,
				},
				..
			}) if token.0.token() == "patrv1.test-token"
		),
		"the deleted workspace is still the one saved: {:?}",
		setup::saved_state()
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_delete(server, ids.current).await;

	let result = setup::run_unattended(
		setup::state(ids.current),
		&["workspace", "delete", &ids.current.to_string()],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the workspace was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
