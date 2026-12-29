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

/// The server goes with the login it was saved for, so the next login is to
/// Patr Cloud unless it names one.
#[tokio::test]
async fn logout_forgets_the_server() {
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
			Some(AppState {
				instance: Instance::Cloud,
				auth: AuthState::LoggedOut {},
				..
			})
		),
		"the server is still saved: {:?}",
		setup::saved_state()
	);
	assert_eq!(setup::saved_json().unwrap().get("serverUrl"), None);
	assert!(setup::requests(server).await.is_empty());
}

/// A server that is saved without a login is forgotten too.
#[tokio::test]
async fn logout_forgets_a_server_without_a_login() {
	setup::reset().await;

	setup::run(
		AppState {
			instance: setup::self_hosted(),
			..AppState::default()
		},
		&["logout"],
	)
	.await
	.expect("the logout failed");

	assert_eq!(setup::saved_json().unwrap().get("serverUrl"), None);
}
