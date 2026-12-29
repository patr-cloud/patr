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

	let state = setup::saved_state().expect("the logout wasn't saved");

	assert_eq!(state.target_channel, Channel::Beta);
	assert!(state.servers.is_empty(), "{state:?}");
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

/// Logged in to one server, that is the one a logout without `--server` is
/// from, and its text names a server that isn't Patr Cloud.
#[tokio::test]
async fn logout_is_from_the_only_server() {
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
		setup::saved_state()
			.expect("the logout wasn't saved")
			.servers
			.is_empty()
	);
	assert!(setup::requests(server).await.is_empty());
}

/// Logged in to several, a logout is from the one `--server` names, and the
/// logins of the others are left as they were.
#[tokio::test]
async fn logout_forgets_only_the_login_of_its_server() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	setup::run(
		setup::state_on_both(setup::uuid(1), setup::uuid(2)),
		&["logout", "--server", &address],
	)
	.await
	.expect("the logout failed");

	let state = setup::saved_state().expect("the logout wasn't saved");
	let login = state
		.server(&Instance::Cloud)
		.expect("the login to Patr Cloud is gone");

	assert_eq!(state.servers.len(), 1);
	assert_eq!(login.token.0.token(), "patrv1.test-token");
	assert_eq!(login.current_workspace, Some(setup::uuid(1)));
	assert!(setup::requests(server).await.is_empty());
}

/// Logged in to several and not told which one, it logs out of none.
#[tokio::test]
async fn logout_needs_the_server_when_there_are_several() {
	setup::reset().await;

	let result = setup::run(
		setup::state_on_both(setup::uuid(1), setup::uuid(2)),
		&["logout"],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::ServerRequired { servers })
				if *servers == [Instance::Cloud, setup::self_hosted()]
		),
		"{result:?}"
	);
	assert!(setup::saved_state().is_none());
}

/// A logout from a server this machine isn't logged in to says so, and
/// changes nothing.
#[tokio::test]
async fn logout_says_when_it_is_not_logged_in_to_the_server() {
	setup::reset().await;
	let address = setup::self_hosted().to_string();

	for (state, text) in [
		(
			setup::state(setup::uuid(1)),
			format!("You are not logged in to {address}."),
		),
		(
			AppState::default(),
			format!("You are not logged in to {address}."),
		),
	] {
		let output = setup::run(state, &["logout", "--server", &address])
			.await
			.expect("the logout failed");

		assert_eq!(output.text, text);
		assert!(setup::saved_state().is_none());
	}
}
