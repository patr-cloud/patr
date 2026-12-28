//! `--server`, through `patr info`: which instance a command talks to, and
//! which login it uses there.

use std::process::Stdio;

use clap::Parser;
use cli::prelude::*;
use wiremock::MockServer;

use super::{mount_user, token_sent};
use crate::{
	login::{EMAIL, user_info},
	setup,
};

/// The token the tests give on the command line.
const GIVEN_TOKEN: &str = "patrv1.given-token";

/// Mount `GET /api/user`, which is where a self-hosted instance has the user.
async fn mount_self_hosted_user(server: &MockServer) {
	setup::mount_self_hosted(server, "/user", user_info()).await;
}

/// The address that `--server` reads as Patr Cloud.
fn cloud() -> String {
	Instance::Cloud.dashboard()
}

/// It is a root flag, so it is taken before the command and after it, and
/// every request then goes under the server's `/api`.
#[tokio::test]
async fn the_flag_goes_before_or_after_the_command() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_self_hosted_user(server).await;

	for argv in [
		["--server", &address, "info", "--token", GIVEN_TOKEN],
		["info", "--server", &address, "--token", GIVEN_TOKEN],
		["info", "--token", GIVEN_TOKEN, "--server", &address],
	] {
		setup::run(AppState::default(), &argv)
			.await
			.expect("info failed");
	}

	assert_eq!(setup::routes(server).await, ["GET /api/user"; 3]);
}

#[tokio::test]
async fn the_server_comes_from_the_environment() {
	let server = setup::reset().await;
	let home = tempfile::tempdir().expect("failed to create a home directory");

	mount_self_hosted_user(server).await;

	let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args(["info", "--token", GIVEN_TOKEN])
		.env("HOME", home.path())
		.env("CONFIG_PATH", home.path().join("cli.json"))
		.env("PATR_SERVER", setup::self_hosted().to_string())
		.env_remove("XDG_DATA_HOME")
		.env_remove("PATR_TOKEN")
		.env_remove("PATR_OUTPUT_TYPE")
		.stdin(Stdio::null())
		.kill_on_drop(true)
		.output()
		.await
		.expect("failed to run patr");

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(setup::routes(server).await, ["GET /api/user"]);
}

/// An address with more to it than where the dashboard is opened isn't one
/// the flag takes, and the refusal says what to give.
#[test]
fn refuses_an_address_that_is_not_the_dashboards() {
	let error = AppArgs::try_parse_from(["patr", "info", "--server", "patr.example.com/api"])
		.expect_err("the address was taken");

	assert!(
		error.to_string().contains(
			"give only the address the dashboard is opened at, like `https://patr.example.com`"
		),
		"{error}"
	);
}

/// Without the flag, a command talks to the server that was saved at login,
/// with the login that was saved for it.
#[tokio::test]
async fn the_saved_server_is_used_without_the_flag() {
	let server = setup::reset().await;

	mount_self_hosted_user(server).await;

	setup::run(setup::self_hosted_state(Uuid::nil()), &["info"])
		.await
		.expect("info failed");

	assert_eq!(setup::routes(server).await, ["GET /api/user"]);
	assert_eq!(token_sent(server).await, "Bearer patrv1.test-token");
}

/// The server that was saved is read from the state file, where it is
/// `serverUrl`, and Patr Cloud is a file without the key.
#[tokio::test]
async fn the_saved_server_is_read_from_the_state_file() {
	let server = setup::reset().await;
	let state = setup::self_hosted_state(Uuid::nil());

	mount_self_hosted_user(server).await;

	assert_eq!(
		serde_json::to_value(&state).unwrap()["serverUrl"],
		setup::self_hosted().to_string()
	);
	assert_eq!(
		serde_json::to_value(setup::state(Uuid::nil()))
			.unwrap()
			.get("serverUrl"),
		None
	);

	let output = setup::run_binary(state, &["info"]).await;

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(setup::routes(server).await, ["GET /api/user"]);
}

/// The flag wins over the server that was saved, in both directions.
#[tokio::test]
async fn the_flag_wins_over_the_saved_server() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	setup::run(
		setup::self_hosted_state(Uuid::nil()),
		&["info", "--server", &cloud(), "--token", GIVEN_TOKEN],
	)
	.await
	.expect("info failed");
	setup::run(
		setup::state(Uuid::nil()),
		&["info", "--server", &address, "--token", GIVEN_TOKEN],
	)
	.await
	.expect("info failed");

	assert_eq!(setup::routes(server).await, ["GET /user", "GET /api/user"]);
}

/// A login is for the server it was saved with, so its token is never sent
/// to another one: a command that is told to talk to another needs a token of
/// its own, and sends nothing without one.
#[tokio::test]
async fn the_saved_login_is_not_used_on_another_server() {
	let server = setup::reset().await;
	let self_hosted = setup::self_hosted();
	let other = "https://patr.example.com".parse::<Instance>().unwrap();

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	for (saved, given) in [
		(Instance::Cloud, self_hosted.clone()),
		(self_hosted.clone(), Instance::Cloud),
		(other, self_hosted),
	] {
		let result = setup::run(
			AppState {
				instance: saved.clone(),
				..setup::state(Uuid::nil())
			},
			&["info", "--server", &given.to_string()],
		)
		.await;

		assert!(
			matches!(
				&result,
				Err(AppError::LoggedInElsewhere { instance, saved: login })
					if *instance == given.to_string() && *login == saved.to_string()
			),
			"the login for {saved} was used on {given}: {result:?}"
		);
	}

	assert!(setup::requests(server).await.is_empty());
}

#[tokio::test]
async fn says_which_server_the_saved_login_is_for() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	let error = setup::run(setup::state(Uuid::nil()), &["info", "--server", &address])
		.await
		.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!(
			"user is not logged in to {address}. The saved login is for {} and is only used \
			 there: pass --token, or run `patr login --server {address}`",
			cloud()
		)
	);
	assert!(setup::requests(server).await.is_empty());
}

/// With a token given, that one is what the other server gets, and never the
/// saved one.
#[tokio::test]
async fn a_token_given_is_the_one_another_server_gets() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_self_hosted_user(server).await;

	setup::run(
		setup::state(Uuid::nil()),
		&["info", "--server", &address, "--token", GIVEN_TOKEN],
	)
	.await
	.expect("info failed");

	assert_eq!(setup::routes(server).await, ["GET /api/user"]);
	assert_eq!(token_sent(server).await, format!("Bearer {GIVEN_TOKEN}"));
}

/// The flag naming the server the login was saved for changes nothing.
#[tokio::test]
async fn the_saved_login_is_used_on_the_server_it_is_for() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_self_hosted_user(server).await;

	setup::run(
		setup::self_hosted_state(Uuid::nil()),
		&["info", "--server", &address],
	)
	.await
	.expect("info failed");

	assert_eq!(token_sent(server).await, "Bearer patrv1.test-token");
}

#[tokio::test]
async fn needs_a_login_on_a_server_without_one() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	let result = setup::run(AppState::default(), &["info", "--server", &address]).await;

	assert!(
		matches!(&result, Err(AppError::NotLoggedIn)),
		"info ran without a login: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}

#[tokio::test]
async fn shows_the_server_when_it_is_not_patr_cloud() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_self_hosted_user(server).await;

	let output = setup::run(setup::self_hosted_state(Uuid::nil()), &["info"])
		.await
		.expect("info failed");

	assert!(
		output
			.text
			.lines()
			.any(|line| line.contains("Server") && line.contains(&address)),
		"{}",
		output.text
	);
	assert_eq!(output.json["serverUrl"], address);
	assert_eq!(output.json["email"], EMAIL);
}

#[tokio::test]
async fn shows_no_server_on_patr_cloud() {
	let server = setup::reset().await;

	mount_user(server).await;

	let output = setup::run(setup::state(Uuid::nil()), &["info"])
		.await
		.expect("info failed");

	assert!(!output.text.contains("Server"), "{}", output.text);
	assert_eq!(output.json.get("serverUrl"), None);
}
