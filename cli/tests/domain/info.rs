//! `patr domain info`.

use super::*;

#[tokio::test]
async fn says_how_to_verify_a_domain_that_is_not() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_domain(server, &ids, false).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["domain", "info", DOMAIN_NAME],
	)
	.await
	.expect("domain info failed");

	for shown in [DOMAIN_NAME, &ids.domain.to_string(), "❌ Unverified"] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	for step in ids.steps() {
		assert!(output.text.contains(&step), "{}", output.text);
	}
	assert_eq!(output.json["isVerified"], false);
}

#[tokio::test]
async fn a_verified_domain_has_nothing_left_to_do() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_domain(server, &ids, true).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["domain", "info", DOMAIN_NAME],
	)
	.await
	.expect("domain info failed");

	assert!(output.text.contains("✅ Verified"), "{}", output.text);
	assert!(!output.text.contains("_patr-verify"), "{}", output.text);
	assert_eq!(output.json["name"], DOMAIN_NAME);
}
