//! `patr managed-url info`.

use super::*;

#[tokio::test]
async fn names_the_deployment_it_sends_requests_to() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["managed-url", "info", &ids.managed_url.to_string()],
	)
	.await
	.expect("managed-url info failed");

	for shown in [
		URL,
		&ids.managed_url.to_string(),
		&format!("proxy to deployment {DEPLOYMENT_NAME}:8080"),
		"✅ Active",
	] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["managedUrl"]["path"], "/api");
}

#[tokio::test]
async fn says_what_a_redirect_does() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(
		server,
		&ids,
		ManagedUrlType::Redirect {
			url: "http://example.org".to_string(),
			permanent_redirect: true,
			http_only: true,
		},
	)
	.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["managed-url", "info", &ids.managed_url.to_string()],
	)
	.await
	.expect("managed-url info failed");

	assert!(
		output
			.text
			.contains("redirect to http://example.org (permanent) (HTTP only)"),
		"{}",
		output.text
	);
}
