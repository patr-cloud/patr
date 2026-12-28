//! `patr registry info`.

use super::*;

#[tokio::test]
async fn prints_the_repository_with_its_url() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_repository(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "info", REPOSITORY_NAME],
	)
	.await
	.expect("registry info failed");

	for shown in [
		REPOSITORY_NAME,
		&ids.repository.to_string(),
		&ids.url(),
		"0 B",
	] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["repository"]["name"], REPOSITORY_NAME);
}

#[tokio::test]
async fn prints_the_url_on_the_registry_of_a_self_hosted_server() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_self_hosted_repository(server, &ids).await;

	let output = setup::run(
		setup::self_hosted_state(ids.workspace),
		&["registry", "info", &ids.repository.to_string()],
	)
	.await
	.expect("registry info failed");

	assert!(
		output.text.contains(&ids.self_hosted_url()),
		"{}",
		output.text
	);
	assert!(
		!output.text.contains("registry.patr.cloud"),
		"{}",
		output.text
	);
}
