//! `patr logout`.

use cli::prelude::*;

use crate::setup;

#[tokio::test]
async fn logout_forgets_the_login_and_keeps_the_channel() {
	let server = setup::reset().await;

	let output = setup::run(
		AppState {
			target_channel: Channel::Beta,
			..setup::state(Uuid::parse_str("00000000000000000000000000000001").unwrap())
		},
		&["logout"],
	)
	.await
	.expect("the logout failed");

	assert!(
		output.text.starts_with("You have been logged out."),
		"{}",
		output.text
	);
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState {
				target_channel: Channel::Beta,
				instance: Instance::Cloud,
				auth: AuthState::LoggedOut {},
			})
		),
		"the login is still saved: {:?}",
		setup::saved_state()
	);
	assert!(setup::requests(server).await.is_empty());
}

#[tokio::test]
async fn logout_saves_nothing_without_a_login() {
	setup::reset().await;

	let output = setup::run(AppState::default(), &["logout"])
		.await
		.expect("the logout failed");

	assert_eq!(output.text, "You are not logged in.");
	assert!(setup::saved_state().is_none());
}

/// The server stays saved, as the channel does, so the next login is to it.
#[tokio::test]
async fn logout_keeps_the_server() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	let output = setup::run(setup::self_hosted_state(setup::uuid(1)), &["logout"])
		.await
		.expect("the logout failed");

	assert_eq!(
		output.text,
		format!("You have been logged out of {address}. Don't forget to revoke your API token!")
	);
	assert!(
		matches!(
			setup::saved_state(),
			Some(AppState { instance, auth: AuthState::LoggedOut {}, .. })
				if instance == setup::self_hosted()
		),
		"the server wasn't kept: {:?}",
		setup::saved_state()
	);
	assert_eq!(setup::saved_json().unwrap()["serverUrl"], address);
	assert!(setup::requests(server).await.is_empty());
}
