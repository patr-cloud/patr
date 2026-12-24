//! `patr registry push`, up to where it runs `docker`.

use super::*;

/// An image given by its digest names no tag, and without a terminal to ask
/// on, nothing is tagged or pushed.
#[tokio::test]
async fn needs_a_tag_before_it_pushes() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&[
			"registry",
			"push",
			"my-app@sha256:0123456789abcdef",
			"-r",
			REPOSITORY_NAME,
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::RunnerError(message)) if message.contains("Pass `-t <tag>`")
		),
		"{result:?}"
	);
	assert_eq!(
		setup::routes(server).await.last(),
		Some(&format!("GET {}", ids.route()))
	);
}
