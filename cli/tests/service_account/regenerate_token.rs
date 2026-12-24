//! `patr service-account regenerate-token`.

use super::*;

/// Mount `POST …/service-account/{service_account_id}/token`.
async fn mount_regenerate(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(format!("{}/token", ids.route())))
		.respond_with(setup::success(RegenerateServiceAccountTokenResponse {
			token: TOKEN.to_string(),
		}))
		.mount(server)
		.await;
}

#[tokio::test]
async fn replaces_the_token_and_prints_the_new_one() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![]).await;
	mount_regenerate(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["service-account", "regenerate-token", ACCOUNT_NAME, "-y"],
	)
	.await
	.expect("regenerating the token failed");

	for shown in [
		format!("Replaced the token of service account `{ACCOUNT_NAME}`"),
		format!("Token: {TOKEN}"),
	] {
		assert!(output.text.contains(&shown), "{}", output.text);
	}
	assert_eq!(output.json["token"], TOKEN);
}

/// The old token stops working at once, so it is never replaced unasked.
#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![]).await;
	mount_regenerate(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["service-account", "regenerate-token", ACCOUNT_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the token was replaced without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
