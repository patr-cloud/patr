//! `patr managed-url verify`.

use super::*;

/// Mount `POST …/verify-configuration`, which finds the record of the URL's
/// host or doesn't.
async fn mount_verify(server: &MockServer, ids: &Ids, configured: bool) {
	Mock::given(method("POST"))
		.and(path(format!("{}/verify-configuration", ids.route())))
		.respond_with(setup::success(VerifyManagedURLConfigurationResponse {
			configured,
		}))
		.mount(server)
		.await;
}

#[tokio::test]
async fn says_when_the_url_is_configured() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;
	mount_verify(server, &ids, true).await;

	let output = setup::run(setup::state(ids.workspace), &["managed-url", "verify", URL])
		.await
		.expect("verifying the managed URL failed");

	assert_eq!(output.text, format!("Managed URL `{URL}` is configured"));
	assert_eq!(output.json["configured"], true);
}

/// A record that isn't found yet is a failure, so a script can wait on it.
#[tokio::test]
async fn fails_when_the_record_is_not_found() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;
	mount_verify(server, &ids, false).await;

	let result = setup::run(setup::state(ids.workspace), &["managed-url", "verify", URL]).await;

	assert!(
		matches!(
			&result,
			Err(AppError::InvalidInput(message))
				if message.starts_with(&format!("Managed URL `{URL}` isn't configured yet."))
		),
		"a managed URL that isn't configured passed: {result:?}"
	);
}
