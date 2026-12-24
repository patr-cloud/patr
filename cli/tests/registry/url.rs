//! `patr registry url`.

use super::*;

/// The URL is all it prints, so it can go straight into `docker push`.
#[tokio::test]
async fn prints_the_url_and_nothing_else() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "url", REPOSITORY_NAME],
	)
	.await
	.expect("registry url failed");

	assert_eq!(output.text, ids.url());
	assert_eq!(output.json["url"], ids.url());
}
