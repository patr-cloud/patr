//! `patr registry build`, up to where it runs `docker`.

use super::*;

/// Without a tag and without a terminal to ask on, nothing is built.
#[tokio::test]
async fn needs_a_tag_before_it_builds() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["registry", "build", "-r", REPOSITORY_NAME],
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
