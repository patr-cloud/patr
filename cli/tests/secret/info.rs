//! `patr secret info`.

use super::*;

#[tokio::test]
async fn prints_the_secret() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["secret", "info", SECRET_NAME],
	)
	.await
	.expect("secret info failed");

	for shown in [SECRET_NAME, &ids.secret.to_string()] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["secret"]["name"], SECRET_NAME);
}
