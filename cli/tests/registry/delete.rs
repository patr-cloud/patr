//! `patr registry delete`.

use super::*;

#[tokio::test]
async fn deletes_the_repository_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteContainerRepositoryResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "delete", REPOSITORY_NAME, "-y"],
	)
	.await
	.expect("deleting the repository failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET /workspace/{}/container-registry", ids.workspace),
			format!("GET {}", ids.route()),
			format!("DELETE {}", ids.route()),
		]
	);
	assert_eq!(
		output.text,
		format!("Deleted repository `{REPOSITORY_NAME}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["registry", "delete", REPOSITORY_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the repository was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
