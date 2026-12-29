//! `--server`, through `patr info`: which server a command talks to, and
//! which login it uses there.

use std::process::Stdio;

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

/// Every request the stub API saw, as its method and its path, with the token
/// it was sent with.
async fn sent(server: &MockServer) -> Vec<(String, String)> {
	setup::requests(server)
		.await
		.iter()
		.map(|request| {
			(
				format!("{} {}", request.method, request.url.path()),
				request
					.headers
					.get("authorization")
					.and_then(|token| token.to_str().ok())
					.unwrap_or_default()
					.to_string(),
			)
		})
		.collect()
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

/// `--help` says there is a variable, and never what it holds.
#[tokio::test]
async fn help_does_not_print_the_server_in_the_environment() {
	let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args(["info", "--help"])
		.env("PATR_SERVER", "https://patr.example.com")
		.stdin(Stdio::null())
		.kill_on_drop(true)
		.output()
		.await
		.expect("failed to run patr");
	let help = String::from_utf8_lossy(&output.stdout);

	assert!(help.contains("PATR_SERVER"), "{help}");
	assert!(!help.contains("patr.example.com"), "{help}");
}

/// An address with more to it than where the dashboard is opened isn't one
/// the flag takes, and the refusal says what to give.
#[tokio::test]
async fn refuses_an_address_that_is_not_the_dashboards() {
	let server = setup::reset().await;

	let result = setup::run(
		setup::state(Uuid::nil()),
		&["info", "--server", "patr.example.com/api"],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::InvalidInput(message))
				if message == "--server: give only the address the dashboard is opened at, like \
							   `https://patr.example.com`"
		),
		"the address was taken: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}

/// An address may be given with a password in it, which the refusal leaves
/// out.
#[tokio::test]
async fn the_refusal_does_not_repeat_a_password() {
	setup::reset().await;

	for address in [
		"https://admin:hunter2@patr.example.com",
		"ftp://admin:hunter2@patr.example.com",
		"https://admin:hunter2@patr example.com",
	] {
		let error = setup::run(AppState::default(), &["info", "--server", address])
			.await
			.expect_err("the address was taken");

		assert!(
			matches!(&error, AppError::InvalidInput(message) if !message.contains("hunter2")),
			"{error}"
		);
	}
}

/// Without the flag, a command talks to the one server this machine is
/// logged in to, whichever it is, with the login it has there.
#[tokio::test]
async fn the_only_server_is_used_without_the_flag() {
	for (state, route) in [
		(setup::state(Uuid::nil()), "GET /user"),
		(setup::self_hosted_state(Uuid::nil()), "GET /api/user"),
	] {
		let server = setup::reset().await;

		mount_user(server).await;
		mount_self_hosted_user(server).await;

		setup::run(state, &["info"]).await.expect("info failed");

		assert_eq!(setup::routes(server).await, [route]);
		assert_eq!(token_sent(server).await, "Bearer patrv1.test-token");
	}
}

/// Logged in to several, the flag says which one, and the command uses the
/// login this machine has there.
#[tokio::test]
async fn the_flag_picks_the_server() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();
	let state = setup::state_on_both(Uuid::nil(), Uuid::nil());

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	for given in [&cloud(), &address] {
		setup::run(state.clone(), &["info", "--server", given])
			.await
			.expect("info failed");
	}

	assert_eq!(
		sent(server).await,
		[
			(
				"GET /user".to_string(),
				"Bearer patrv1.test-token".to_string()
			),
			(
				"GET /api/user".to_string(),
				format!("Bearer {}", setup::SELF_HOSTED_TOKEN)
			),
		]
	);
}

/// Logged in to several and not told which one, a command talks to none of
/// them, whether it was given a token or not.
#[tokio::test]
async fn several_servers_need_the_flag() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	for argv in [&["info"][..], &["info", "--token", GIVEN_TOKEN]] {
		let error = setup::run(setup::state_on_both(Uuid::nil(), Uuid::nil()), argv)
			.await
			.unwrap_err();

		assert!(
			matches!(
				&error,
				AppError::ServerRequired { servers }
					if *servers == [Instance::Cloud, setup::self_hosted()]
			),
			"{error:?}"
		);
		assert_eq!(
			error.to_string(),
			format!(
				"Logged in to more than one server: {}, {address}. Pass `--server`.",
				cloud()
			)
		);
	}

	assert!(setup::requests(server).await.is_empty());
}

/// A login is for one server, and its token is never sent to another. So a
/// command that is told to talk to a server this machine has no login for
/// isn't logged in, and says where this machine is.
#[tokio::test]
async fn a_server_without_a_login_is_not_logged_in() {
	let server = setup::reset().await;
	let self_hosted = setup::self_hosted();
	let other = "https://patr.example.com".parse::<Instance>().unwrap();

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	for (state, given, logged_in_to, message) in [
		(
			AppState::default(),
			self_hosted.clone(),
			vec![],
			format!("Not logged in to {self_hosted}. Run `patr login`."),
		),
		(
			setup::state(Uuid::nil()),
			self_hosted.clone(),
			vec![Instance::Cloud],
			format!(
				"Not logged in to {self_hosted}. Run `patr login`. Logged in to: {}.",
				cloud()
			),
		),
		(
			setup::self_hosted_state(Uuid::nil()),
			Instance::Cloud,
			vec![self_hosted.clone()],
			format!(
				"Not logged in to {}. Run `patr login`. Logged in to: {self_hosted}.",
				cloud()
			),
		),
		(
			setup::state_on_both(Uuid::nil(), Uuid::nil()),
			other.clone(),
			vec![Instance::Cloud, self_hosted.clone()],
			format!(
				"Not logged in to {other}. Run `patr login`. Logged in to: {}, {self_hosted}.",
				cloud()
			),
		),
	] {
		let error = setup::run(state, &["info", "--server", &given.to_string()])
			.await
			.unwrap_err();

		assert!(
			matches!(
				&error,
				AppError::NotLoggedIn { server, others }
					if *server == given && *others == logged_in_to
			),
			"{error:?}"
		);
		assert_eq!(error.to_string(), message);
	}

	assert!(setup::requests(server).await.is_empty());
}

/// A server that is over `http://` and isn't on this machine is warned of,
/// once, by a command that works out which server it talks to.
#[tokio::test]
async fn warns_of_a_server_that_is_not_over_https() {
	let server = setup::reset().await;

	for (address, warnings) in [
		("http://patr.example.com".to_string(), 1),
		(setup::self_hosted().to_string(), 0),
	] {
		let output = setup::run_binary(AppState::default(), &["info", "--server", &address]).await;
		let stderr = String::from_utf8_lossy(&output.stderr);

		assert_eq!(
			stderr
				.matches(&format!("Warning: {address} isn't over HTTPS"))
				.count(),
			warnings,
			"{stderr}"
		);
		assert!(
			stderr.contains(&format!("Not logged in to {address}.")),
			"{stderr}"
		);
	}

	assert!(setup::requests(server).await.is_empty());
}

/// With a token given, a server needs no login, and that token is the one it
/// gets, never one that was saved for another.
#[tokio::test]
async fn a_token_given_needs_no_login_on_the_server() {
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

/// Without the flag, a token given goes to the one server this machine is
/// logged in to, as the login it has there would.
#[tokio::test]
async fn a_token_given_goes_to_the_only_server() {
	let server = setup::reset().await;

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	setup::run(
		setup::self_hosted_state(Uuid::nil()),
		&["info", "--token", GIVEN_TOKEN],
	)
	.await
	.expect("info failed");

	assert_eq!(setup::routes(server).await, ["GET /api/user"]);
	assert_eq!(token_sent(server).await, format!("Bearer {GIVEN_TOKEN}"));
}

/// Each login has a token and a current workspace of its own, and a command
/// uses the ones of the server it talks to.
#[tokio::test]
async fn a_server_has_its_own_token_and_workspace() {
	let (cloud_workspace, self_hosted_workspace) = (setup::uuid(1), setup::uuid(2));
	let state = setup::state_on_both(cloud_workspace, self_hosted_workspace);

	for (given, route, token) in [
		(
			cloud(),
			format!("GET /workspace/{cloud_workspace}"),
			"Bearer patrv1.test-token".to_string(),
		),
		(
			setup::self_hosted().to_string(),
			format!("GET /api/workspace/{self_hosted_workspace}"),
			format!("Bearer {}", setup::SELF_HOSTED_TOKEN),
		),
	] {
		let server = setup::reset().await;

		setup::run(state.clone(), &["workspace", "info", "--server", &given])
			.await
			.expect("workspace info failed");

		let sent = sent(server).await;

		assert!(!sent.is_empty());
		assert!(
			sent.iter()
				.all(|request| *request == (route.clone(), token.clone())),
			"{sent:?}"
		);
	}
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

/// Run the `patr` binary with `argv`, with `state_file` as what its state
/// file holds, and `installed` as the state of a CLI that is installed in
/// its home directory.
async fn run_with_state_files(
	state_file: &str,
	installed: &AppState,
	argv: &[&str],
) -> std::process::Output {
	let home = tempfile::tempdir().expect("failed to create a home directory");
	let state_path = home.path().join("cli.json");

	std::fs::write(&state_path, state_file).expect("failed to write the CLI state");
	for data_dir in [".local/share", "Library/Application Support"] {
		let installed_path = home.path().join(data_dir).join("patr/cli/config.json");

		std::fs::create_dir_all(installed_path.parent().unwrap())
			.expect("failed to create the data directory");
		std::fs::write(installed_path, serde_json::to_string(installed).unwrap())
			.expect("failed to write the installed CLI's state");
	}

	tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args(argv)
		.env("HOME", home.path())
		.env("CONFIG_PATH", &state_path)
		.env_remove("XDG_DATA_HOME")
		.env_remove("PATR_TOKEN")
		.env_remove("PATR_OUTPUT_TYPE")
		.env_remove("PATR_SERVER")
		.stdin(Stdio::null())
		.kill_on_drop(true)
		.output()
		.await
		.expect("failed to run patr")
}

/// In the state file, every login names its server as `serverUrl`, Patr
/// Cloud's too, and that is where a command reads its login from.
#[tokio::test]
async fn every_login_in_the_state_file_names_its_server() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();
	let state = setup::state_on_both(Uuid::nil(), Uuid::nil());
	let file = serde_json::to_value(&state).unwrap();

	assert_eq!(file["servers"][0]["serverUrl"], cloud());
	assert_eq!(file["servers"][1]["serverUrl"], address);
	for key in ["serverUrl", "token", "currentWorkspace"] {
		assert_eq!(file.get(key), None, "{file}");
	}

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	for given in [&cloud(), &address] {
		let output = setup::run_binary(state.clone(), &["info", "--server", given]).await;

		assert!(
			output.status.success(),
			"{}",
			String::from_utf8_lossy(&output.stderr)
		);
	}

	assert_eq!(
		sent(server).await,
		[
			(
				"GET /user".to_string(),
				"Bearer patrv1.test-token".to_string()
			),
			(
				"GET /api/user".to_string(),
				format!("Bearer {}", setup::SELF_HOSTED_TOKEN)
			),
		]
	);
}

/// A login is a token and the server it is for. So only the one state file
/// is read: another one's server never ends up with this one's token.
#[tokio::test]
async fn the_state_file_is_the_only_one_read() {
	let server = setup::reset().await;
	let state = AppState {
		servers: vec![Server {
			instance: Instance::Cloud,
			token: GIVEN_TOKEN.parse().unwrap(),
			current_workspace: None,
		}],
		..AppState::default()
	};

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	let output = run_with_state_files(
		&serde_json::to_string(&state).unwrap(),
		&setup::self_hosted_state(Uuid::nil()),
		&["info"],
	)
	.await;

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(setup::routes(server).await, ["GET /user"]);
	assert_eq!(token_sent(server).await, format!("Bearer {GIVEN_TOKEN}"));
}

/// A state file that is logged out stays logged out, whatever another one
/// holds.
#[tokio::test]
async fn a_logged_out_state_file_has_no_login() {
	let server = setup::reset().await;

	mount_user(server).await;

	let output = run_with_state_files(
		&serde_json::to_string(&AppState::default()).unwrap(),
		&setup::state(Uuid::nil()),
		&["info"],
	)
	.await;

	assert!(!output.status.success());
	assert!(setup::requests(server).await.is_empty());
}

/// A login without a `serverUrl` isn't Patr Cloud's: the state file can't be
/// read. One that can't be read doesn't say which server its commands talked
/// to, so a token isn't sent to Patr Cloud for want of one, and only a
/// command that names its server goes on.
#[tokio::test]
async fn a_state_file_that_cannot_be_read_needs_the_server_named() {
	let server = setup::reset().await;
	let address = setup::self_hosted().to_string();
	let state_file = r#"{"servers":[{"token":"patrv1.test-token"}]}"#;

	mount_user(server).await;
	mount_self_hosted_user(server).await;

	for argv in [&["info"][..], &["info", "--token", GIVEN_TOKEN]] {
		let output = run_with_state_files(state_file, &AppState::default(), argv).await;

		assert!(!output.status.success());
		assert!(
			String::from_utf8_lossy(&output.stderr).contains("error loading CLI state"),
			"{}",
			String::from_utf8_lossy(&output.stderr)
		);
	}
	assert!(setup::requests(server).await.is_empty());

	let output = run_with_state_files(
		state_file,
		&AppState::default(),
		&["info", "--token", GIVEN_TOKEN, "--server", &address],
	)
	.await;

	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(setup::routes(server).await, ["GET /api/user"]);
}

/// A CLI from before there were servers saved its one login at the top of
/// the file. That isn't read, so the file is one that is logged out.
#[tokio::test]
async fn a_state_file_from_before_servers_is_logged_out() {
	let server = setup::reset().await;
	let state_file = format!(r#"{{"targetChannel":"beta","token":"{GIVEN_TOKEN}"}}"#);

	mount_user(server).await;

	let output = run_with_state_files(&state_file, &AppState::default(), &["info"]).await;

	assert!(!output.status.success());
	assert!(
		String::from_utf8_lossy(&output.stderr).contains("Not logged in to"),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(setup::requests(server).await.is_empty());
}
