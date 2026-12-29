//! `patr registry image delete`.

use super::*;
use crate::terminal::{Key, Terminal};

#[tokio::test]
async fn deletes_the_image_given_by_digest() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("{}/manifest/{DIGEST}", ids.route());

	mount_repository(server, &ids).await;
	Mock::given(method("DELETE"))
		.and(path(route.as_str()))
		.respond_with(setup::success(DeleteContainerRepositoryManifestResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"registry",
			"image",
			"delete",
			"-r",
			REPOSITORY_NAME,
			DIGEST,
			"-y",
		],
	)
	.await
	.expect("deleting the image failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET /workspace/{}/container-registry", ids.workspace),
			format!("GET {}", ids.route()),
			format!("DELETE {route}"),
		]
	);
	assert_eq!(
		output.text,
		format!("Deleted image `{DIGEST}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["registry", "image", "delete", "-r", REPOSITORY_NAME, DIGEST],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the image was deleted without `-y`: {result:?}"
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
		&[
			"registry",
			"image",
			"delete",
			"-r",
			&ids.repository.to_string(),
			DIGEST,
		],
	)
	.sees(&format!(
		"Are you sure you want to delete the image `{DIGEST}` from {}?",
		ids.self_hosted_url()
	))
	.presses(Key::Escape)
	.ends();

	assert!(shown.contains("Aborted."), "{shown}");
	setup::assert_no_writes(server).await;
}
