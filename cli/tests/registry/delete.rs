//! `patr registry delete`.

use super::*;
use crate::terminal::{Key, Terminal};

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

/// The question names the repository by its path in the registry, which on a
/// self-hosted server is at the server's own address.
#[tokio::test]
async fn names_the_repository_of_a_self_hosted_server_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_self_hosted_repository(server, &ids).await;

	let shown = Terminal::run(
		setup::self_hosted_state(ids.workspace),
		&["registry", "delete", &ids.repository.to_string()],
	)
	.sees(&format!(
		"Are you sure you want to delete {}?",
		ids.self_hosted_url()
	))
	.presses(Key::Escape)
	.ends();

	assert!(shown.contains("Aborted."), "{shown}");
	setup::assert_no_writes(server).await;
}
