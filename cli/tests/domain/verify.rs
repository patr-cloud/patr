//! `patr domain verify`.

use super::*;

/// Mount `POST /workspace/{id}/domain/{domain_id}/verify`, which finds the
/// record or doesn't.
async fn mount_verify(server: &MockServer, ids: &Ids, verified: bool) {
	Mock::given(method("POST"))
		.and(path(format!("{}/verify", ids.route())))
		.respond_with(setup::success(VerifyDomainInWorkspaceResponse { verified }))
		.mount(server)
		.await;
}

#[tokio::test]
async fn says_when_the_domain_is_verified() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_domain(server, &ids, false).await;
	mount_verify(server, &ids, true).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["domain", "verify", DOMAIN_NAME],
	)
	.await
	.expect("verifying the domain failed");

	assert_eq!(output.text, format!("Domain `{DOMAIN_NAME}` is verified"));
	assert_eq!(output.json["verified"], true);
}

/// A record that isn't found yet is a failure, so a script can wait on it.
#[tokio::test]
async fn fails_with_what_to_do_when_the_record_is_not_found() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_domain(server, &ids, false).await;
	mount_verify(server, &ids, false).await;

	let result = setup::run(
		setup::state(ids.workspace),
		&["domain", "verify", DOMAIN_NAME],
	)
	.await;

	let Err(AppError::InvalidInput(message)) = &result else {
		panic!("a domain that isn't verified passed: {result:?}");
	};

	assert!(
		message.starts_with(&format!("Domain `{DOMAIN_NAME}` isn't verified yet.")),
		"{message}"
	);
	for step in ids.steps() {
		assert!(message.contains(&step), "{message}");
	}
}
