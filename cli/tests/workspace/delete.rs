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

	let state = setup::saved_state().expect("the deleted workspace is still the one saved");
	let login = state
		.server(&Instance::Cloud)
		.expect("the login to Patr Cloud is gone");

	assert_eq!(state.servers.len(), 1);
	assert_eq!(login.token.0.token(), "patrv1.test-token");
	assert_eq!(login.current_workspace, None);
}

/// Logged in to several servers, the workspace is forgotten in the login of
/// the one it was deleted on. Another server's login that is in a workspace
/// with the same ID is left as it was.
#[tokio::test]
async fn forgets_the_workspace_in_the_login_of_its_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	Mock::given(method("DELETE"))
		.and(path(format!("/api/workspace/{}", ids.current)))
		.respond_with(setup::success(DeleteWorkspaceResponse))
		.mount(server)
		.await;

	setup::run(
		setup::state_on_both(ids.current, ids.current),
		&[
			"workspace",
			"delete",
			&ids.current.to_string(),
			"-y",
			"--server",
			&address,
		],
	)
	.await
	.expect("deleting the workspace failed");

	assert_eq!(
		routes(server).await,
		[
			format!("GET /api/workspace/{}", ids.current),
			format!("DELETE /api/workspace/{}", ids.current),
		]
	);
	assert_eq!(
		current_workspaces(setup::saved_state()),
		[Some(ids.current), None]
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
