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

/// On a self-hosted server, the registry is at the server's own address.
#[tokio::test]
async fn prints_the_url_on_the_registry_of_a_self_hosted_server() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_self_hosted_repository(server, &ids).await;

	let output = setup::run(
		setup::self_hosted_state(ids.workspace),
		&["registry", "url", &ids.repository.to_string()],
	)
	.await
	.expect("registry url failed");

	assert_eq!(output.text, ids.self_hosted_url());
	assert_eq!(output.json["url"], ids.self_hosted_url());
	assert_eq!(
		setup::routes(server).await,
		[format!("GET /api{}", ids.route())]
	);
}
