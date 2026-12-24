//! `patr role delete`.

use super::*;

/// Mount `DELETE /workspace/{id}/rbac/role/{role_id}`.
async fn mount_delete(server: &MockServer, ids: &Ids) {
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteRoleResponse))
		.mount(server)
		.await;
}

/// Whether the one `DELETE` the stub API saw asked for the role to be taken
/// away from everyone who holds it.
async fn removed_bindings(server: &MockServer) -> String {
	let deletes = setup::requests(server)
		.await
		.into_iter()
		.filter(|request| request.method.as_str() == "DELETE")
		.collect::<Vec<_>>();

	assert_eq!(deletes.len(), 1, "expected one delete, got {deletes:?}");

	deletes[0]
		.url
		.query_pairs()
		.find(|(key, _)| key == "removeBindings")
		.map(|(_, value)| value.into_owned())
		.expect("the delete doesn't say what to do with the bindings")
}

#[tokio::test]
async fn deletes_the_role_and_leaves_its_bindings_to_the_api() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_delete(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["role", "delete", ROLE_NAME, "-y"],
	)
	.await
	.expect("deleting the role failed");

	assert_eq!(removed_bindings(server).await, "false");
	assert_eq!(
		output.text,
		format!("Deleted role `{ROLE_NAME}` successfully")
	);
}

#[tokio::test]
async fn takes_the_role_away_from_everyone_when_asked_to() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_delete(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&["role", "delete", ROLE_NAME, "--remove-bindings", "-y"],
	)
	.await
	.expect("deleting the role failed");

	assert_eq!(removed_bindings(server).await, "true");
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;

	let result =
		setup::run_unattended(setup::state(ids.workspace), &["role", "delete", ROLE_NAME]).await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the role was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
