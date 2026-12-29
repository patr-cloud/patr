//! `patr runner setup`.

use std::{os::unix::fs::PermissionsExt, path::Path, process::Stdio};

use cli::prelude::*;
use common::prelude::{DatabaseConfig, RunnerSettings, RunningEnvironment};
use docker::prelude::DockerSettings;
use models::api::{
	DeploymentType,
	workspace::{GetWorkspaceInfoResponse, Workspace, runner::*},
};
use tempfile::TempDir;
use wiremock::{
	Mock,
	MockServer,
	matchers::{header, method, path},
};

use crate::{
	setup::{self, run},
	terminal::{Key, Terminal},
};

/// The token a logged-in [`setup::state`] sends.
const USER_TOKEN: &str = "patrv1.test-token";
/// The token in a config written before the test runs.
pub const OLD_TOKEN: &str = "patr_rn_old-token";
/// The token the stub API hands out, and the one tests pass on the command
/// line.
const NEW_TOKEN: &str = "patr_rn_new-token";

pub struct Ids {
	pub workspace: Uuid,
	/// The runner being set up.
	pub runner: Uuid,
	/// The runner a config already on the machine belongs to, when it isn't
	/// [`Ids::runner`].
	other_runner: Uuid,
}

impl Ids {
	pub fn new() -> Self {
		Self {
			workspace: Uuid::parse_str("00000000000000000000000000000001").unwrap(),
			runner: Uuid::parse_str("00000000000000000000000000000021").unwrap(),
			other_runner: Uuid::parse_str("00000000000000000000000000000022").unwrap(),
		}
	}
}

/// Mount `GET /workspace/{id}` returning the test workspace, which is what a
/// workspace given by ID is checked with.
async fn mount_workspace(server: &MockServer, ids: &Ids) {
	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}", ids.workspace)))
		.respond_with(setup::success(GetWorkspaceInfoResponse {
			workspace: WithId::new(
				ids.workspace,
				Workspace {
					name: "test-workspace".to_string(),
					super_admin_id: Uuid::nil(),
				},
			),
		}))
		.mount(server)
		.await;
}

/// Mount `GET /workspace/{id}/runner/{runner_id}` for a runner called `name`,
/// answering only requests that carry `token`.
pub async fn mount_runner_info(
	server: &MockServer,
	ids: &Ids,
	runner_id: Uuid,
	name: &str,
	token: &str,
) {
	mount_runner_info_under(server, "", ids, runner_id, name, token).await;
}

/// Mount the same where [`setup::self_hosted`] has it, under `/api`.
pub async fn mount_self_hosted_runner_info(
	server: &MockServer,
	ids: &Ids,
	runner_id: Uuid,
	name: &str,
	token: &str,
) {
	mount_runner_info_under(server, "/api", ids, runner_id, name, token).await;
}

/// Mount `GET <prefix>/workspace/{id}/runner/{runner_id}` for a runner called
/// `name`, answering only requests that carry `token`.
async fn mount_runner_info_under(
	server: &MockServer,
	prefix: &str,
	ids: &Ids,
	runner_id: Uuid,
	name: &str,
	token: &str,
) {
	Mock::given(method("GET"))
		.and(path(format!(
			"{prefix}/workspace/{}/runner/{}",
			ids.workspace, runner_id
		)))
		.and(header("authorization", format!("Bearer {token}").as_str()))
		.respond_with(setup::success(GetRunnerInfoResponse {
			runner: WithId::new(
				runner_id,
				Runner {
					name: name.to_string(),
					connected: true,
					last_seen: None,
					version: "0.1.0".parse().expect("valid semver"),
				},
			),
		}))
		.mount(server)
		.await;
}

/// Write a config for `runner_id` holding [`OLD_TOKEN`], with an HTTP ingress
/// port setup wouldn't default to, so a rewrite that loses it is visible.
pub fn write_config(config_path: &Path, ids: &Ids, runner_id: Uuid) {
	write_config_for(config_path, ids, runner_id, Instance::Cloud);
}

/// Write the same config for a runner of `instance`.
pub fn write_config_for(config_path: &Path, ids: &Ids, runner_id: Uuid, instance: Instance) {
	let config = RunnerSettings {
		instance,
		workspace_id: ids.workspace,
		runner_id,
		api_token: OLD_TOKEN.parse().unwrap(),
		user_agent: constants::USER_AGENT,
		environment: RunningEnvironment::Development,
		database: DatabaseConfig {
			file: config_path
				.with_extension("db")
				.to_string_lossy()
				.to_string(),
			connection_limit: 10,
		},
		data: DockerSettings {
			docker_swarm_listen_addr: "127.0.0.1:2377".to_string(),
			ingress_http_listen_port: 8080,
			ingress_https_listen_port: 8443,
			runner_exposure_type: RunnerExposureType::Private,
			enable_ipv6: false,
		},
	};

	std::fs::write(config_path, serde_json::to_string(&config).unwrap())
		.expect("failed to write the runner config");
}

/// The runner config at `config_path`.
fn read_config(config_path: &Path) -> RunnerSettings<DockerSettings> {
	serde_json::from_str(
		&std::fs::read_to_string(config_path).expect("failed to read the runner config"),
	)
	.expect("failed to parse the runner config")
}

/// The token the runner config at `config_path` holds.
fn config_token(config_path: &Path) -> String {
	read_config(config_path).api_token.0.token().to_string()
}

/// A temp dir and the runner config path inside it. The dir must outlive the
/// path.
fn config_dir() -> (TempDir, String) {
	let dir = tempfile::tempdir().expect("failed to create a temp dir");
	let config_path = dir.path().join("runner.json").display().to_string();
	(dir, config_path)
}

/// A pasted runner token is checked against the runner using that token, and
/// reconnecting the runner this host already runs changes only the token.
#[tokio::test]
async fn reconnect_with_token_updates_only_the_token() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.runner);
	mount_runner_info(server, &ids, ids.runner, "test-runner", NEW_TOKEN).await;

	let output = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			NEW_TOKEN,
			"-c",
			&config_path,
		],
	)
	.await
	.expect("setup failed");

	let config_path = Path::new(&config_path);
	let config = read_config(config_path);
	assert_eq!(config_token(config_path), NEW_TOKEN);
	assert_eq!(config.data.ingress_http_listen_port, 8080);
	assert_eq!(
		std::fs::metadata(config_path).unwrap().permissions().mode() & 0o777,
		0o600
	);

	assert_eq!(
		output.json["runnerId"].as_str(),
		Some(ids.runner.to_string().as_str())
	);
	assert_eq!(output.json["name"].as_str(), Some("test-runner"));
	assert!(
		!output.json.to_string().contains(NEW_TOKEN),
		"the JSON output leaks the runner's token"
	);
}

/// A user's API token isn't a runner token, and is refused before anything is
/// sent or written.
#[tokio::test]
async fn reconnect_rejects_a_user_token() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	let result = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			"patr_at_user-token",
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(result.is_err(), "a `patr_at_` token was accepted");
	assert!(setup::requests(server).await.is_empty());
	assert!(!Path::new(&config_path).exists());
}

/// A service account's token isn't a runner token either, and is refused
/// before anything is sent or written.
#[tokio::test]
async fn reconnect_rejects_a_service_account_token() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	let result = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			"patr_sa_service-account-token",
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(result.is_err(), "a `patr_sa_` token was accepted");
	assert!(setup::requests(server).await.is_empty());
	assert!(!Path::new(&config_path).exists());
}

/// A config for another runner isn't replaced without `--force`. Logged out,
/// the runner it belongs to can't be looked up, so it's named by ID.
#[tokio::test]
async fn reconnect_refuses_another_runners_config() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.other_runner);

	let result = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			NEW_TOKEN,
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::RunnerError(message))
				if message.contains(&format!("already runs runner `{}`", ids.other_runner))
					&& message.contains("`--force` (`-f`)")
		),
		"another runner's config wasn't refused, or the refusal doesn't name it: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
	assert_eq!(config_token(Path::new(&config_path)), OLD_TOKEN);
}

/// Logged in, refusing another runner's config names the runner it belongs to,
/// and nothing is regenerated.
#[tokio::test]
async fn reconnect_names_the_runner_this_machine_runs() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.other_runner);
	mount_workspace(server, &ids).await;
	mount_runner_info(server, &ids, ids.other_runner, "other-runner", USER_TOKEN).await;

	let result = run(
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"-y",
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::RunnerError(message))
				if message.contains("already runs runner `other-runner`")
					&& message.contains("`--force` (`-f`)")
		),
		"the refusal doesn't name the runner this machine runs: {result:?}"
	);
	assert_eq!(
		setup::requests(server)
			.await
			.iter()
			.map(|req| format!("{} {}", req.method, req.url.path()))
			.collect::<Vec<_>>(),
		[
			format!("GET /workspace/{}", ids.workspace),
			format!(
				"GET /workspace/{}/runner/{}",
				ids.workspace, ids.other_runner
			),
		]
	);
	assert_eq!(config_token(Path::new(&config_path)), OLD_TOKEN);
}

/// Logged in and without a token, `-y` regenerates the runner's token without
/// asking.
#[tokio::test]
async fn reconnect_regenerates_the_token_with_yes() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.runner);
	mount_workspace(server, &ids).await;
	mount_runner_info(server, &ids, ids.runner, "test-runner", USER_TOKEN).await;
	Mock::given(method("POST"))
		.and(path(format!(
			"/workspace/{}/runner/{}/token",
			ids.workspace, ids.runner
		)))
		.and(header(
			"authorization",
			format!("Bearer {USER_TOKEN}").as_str(),
		))
		.respond_with(setup::success(RegenerateRunnerTokenResponse {
			token: NEW_TOKEN.to_string(),
		}))
		.expect(1)
		.mount(server)
		.await;

	run(
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"-y",
			"-c",
			&config_path,
		],
	)
	.await
	.expect("setup failed");

	assert_eq!(config_token(Path::new(&config_path)), NEW_TOKEN);
	server.verify().await;
}

/// Without a TTY or `-y`, the token isn't regenerated. This runs the binary
/// with a null stdin, since the test's own stdin is a terminal when the suite
/// is run by hand.
#[tokio::test]
async fn reconnect_regenerate_needs_yes_without_a_tty() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.runner);
	mount_workspace(server, &ids).await;
	mount_runner_info(server, &ids, ids.runner, "test-runner", USER_TOKEN).await;

	let state_path = dir.path().join("cli.json");
	std::fs::write(
		&state_path,
		serde_json::to_string(&setup::state(ids.workspace)).unwrap(),
	)
	.expect("failed to write the CLI state");

	let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args([
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
		])
		.env("HOME", dir.path())
		.env("CONFIG_PATH", &state_path)
		.env_remove("XDG_DATA_HOME")
		.env_remove("PATR_RUNNER_TOKEN")
		.stdin(Stdio::null())
		.output()
		.await
		.expect("failed to run patr");

	assert!(
		!output.status.success(),
		"setup regenerated the token without `-y`"
	);
	assert!(
		String::from_utf8_lossy(&output.stderr).contains("Pass -y to confirm it"),
		"setup failed for another reason: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(
		setup::requests(server)
			.await
			.iter()
			.map(|req| format!("{} {}", req.method, req.url.path()))
			.collect::<Vec<_>>(),
		[
			format!("GET /workspace/{}", ids.workspace),
			format!("GET /workspace/{}/runner/{}", ids.workspace, ids.runner),
		]
	);
	assert_eq!(config_token(Path::new(&config_path)), OLD_TOKEN);
}

/// Creating a runner needs a login, and fails before anything is sent.
#[tokio::test]
async fn new_needs_a_login() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	let result = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(matches!(result, Err(AppError::NotLoggedIn { .. })));
	assert!(setup::requests(server).await.is_empty());
	assert!(!Path::new(&config_path).exists());
}

/// A config already on the machine isn't replaced by a new runner without
/// `--force`, and the refusal names the runner it belongs to. Nothing is
/// created.
#[tokio::test]
async fn new_names_the_runner_this_machine_runs() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.other_runner);
	mount_workspace(server, &ids).await;
	mount_runner_info(server, &ids, ids.other_runner, "other-runner", USER_TOKEN).await;

	let result = run(
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::RunnerError(message))
				if message.contains("already runs runner `other-runner`")
					&& message.contains("`--force` (`-f`)")
		),
		"the refusal doesn't name the runner this machine runs: {result:?}"
	);
	assert_eq!(
		setup::requests(server)
			.await
			.iter()
			.map(|req| format!("{} {}", req.method, req.url.path()))
			.collect::<Vec<_>>(),
		[
			format!("GET /workspace/{}", ids.workspace),
			format!(
				"GET /workspace/{}/runner/{}",
				ids.workspace, ids.other_runner
			),
		]
	);
	assert_eq!(config_token(Path::new(&config_path)), OLD_TOKEN);
}

/// `--force` is the confirmation for replacing another runner's config, so it
/// goes ahead with nothing else given and nothing asked, even without a TTY,
/// and says which runner it replaces.
#[tokio::test]
async fn new_force_replaces_another_runners_config_without_asking() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, config_path) = config_dir();

	write_config(Path::new(&config_path), &ids, ids.other_runner);
	mount_workspace(server, &ids).await;
	mount_create_runner(server, &ids).await;

	let output = run_without_a_tty(
		&dir,
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-f",
			"-c",
			&config_path,
			"--exposure",
			"public-dns",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await;

	assert!(
		output.status.success(),
		"setup failed: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(
		String::from_utf8_lossy(&output.stderr)
			.contains(&format!("already runs runner `{}`", ids.other_runner)),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert_eq!(
		setup::routes(server).await,
		[format!("POST /workspace/{}/runner", ids.workspace)]
	);

	let config = read_config(Path::new(&config_path));

	assert_eq!(config.runner_id, ids.runner);
	assert_eq!(config.api_token.0.token(), NEW_TOKEN);
}

/// A config that can't be read is still refused without `--force`, without
/// naming a runner.
#[tokio::test]
async fn new_refuses_an_unreadable_config() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	std::fs::write(&config_path, "not a runner config").expect("failed to write the config");
	mount_workspace(server, &ids).await;

	let result = run(
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::RunnerError(message))
				if message.starts_with("This machine already has a runner config at")
					&& message.contains("`--force` (`-f`)")
		),
		"an unreadable config wasn't refused: {result:?}"
	);
	assert_eq!(
		setup::requests(server)
			.await
			.iter()
			.map(|req| format!("{} {}", req.method, req.url.path()))
			.collect::<Vec<_>>(),
		[format!("GET /workspace/{}", ids.workspace)]
	);
	assert_eq!(
		std::fs::read_to_string(&config_path).unwrap(),
		"not a runner config"
	);
}

/// Run the binary with a null stdin, so nothing can be asked, as `state` and
/// with `HOME` in `dir`.
async fn run_without_a_tty(dir: &TempDir, state: AppState, args: &[&str]) -> std::process::Output {
	let state_path = dir.path().join("cli.json");
	std::fs::write(&state_path, serde_json::to_string(&state).unwrap())
		.expect("failed to write the CLI state");

	tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
		.args(args)
		.env("HOME", dir.path())
		.env("CONFIG_PATH", &state_path)
		.env_remove("XDG_DATA_HOME")
		.env_remove("PATR_RUNNER_TOKEN")
		.env_remove("PATR_WORKSPACE")
		.env_remove("PATR_TOKEN")
		.stdin(Stdio::null())
		.output()
		.await
		.expect("failed to run patr")
}

/// Mount `POST /workspace/{id}/runner` creating [`Ids::runner`] with
/// [`NEW_TOKEN`].
async fn mount_create_runner(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(format!("/workspace/{}/runner", ids.workspace)))
		.respond_with(setup::success(CreateRunnerResponse {
			id: OnlyId::only_id(ids.runner),
			token: NEW_TOKEN.to_string(),
		}))
		.mount(server)
		.await;
}

/// With every setting given by its flag, nothing is asked, and the config
/// holds what the flags gave.
#[tokio::test]
async fn new_takes_every_setting_from_its_flag() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	mount_workspace(server, &ids).await;
	mount_create_runner(server, &ids).await;

	let output = run(
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
			"--docker-swarm-listen-addr",
			"10.0.0.1:2377",
			"--ingress-http-listen-port",
			"8080",
			"--ingress-https-listen-port",
			"8443",
			"--runner-exposure-type",
			"public-ip",
			"--ip-address",
			"203.0.113.7,203.0.113.8",
		],
	)
	.await
	.expect("setup failed");

	assert_eq!(
		setup::sole_body::<CreateRunnerRequest>(
			server,
			"POST",
			&format!("/workspace/{}/runner", ids.workspace)
		)
		.await,
		CreateRunnerRequest {
			name: "test-runner".to_string()
		}
	);

	let config = read_config(Path::new(&config_path));
	assert_eq!(config.runner_id, ids.runner);
	assert_eq!(config_token(Path::new(&config_path)), NEW_TOKEN);
	assert_eq!(config.data.docker_swarm_listen_addr, "10.0.0.1:2377");
	assert_eq!(config.data.ingress_http_listen_port, 8080);
	assert_eq!(config.data.ingress_https_listen_port, 8443);
	assert_eq!(
		config.data.runner_exposure_type,
		RunnerExposureType::PublicIP {
			ip_addresses: vec![
				"203.0.113.7".parse().unwrap(),
				"203.0.113.8".parse().unwrap()
			]
		}
	);
	assert!(
		!output.json.to_string().contains(NEW_TOKEN) && !output.text.contains(NEW_TOKEN),
		"the output leaks the runner's token"
	);
}

/// A setting that goes with another exposure is refused before the runner is
/// created.
#[tokio::test]
async fn new_refuses_a_setting_of_another_exposure() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	mount_workspace(server, &ids).await;
	mount_create_runner(server, &ids).await;

	let result = run(
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
			"--exposure",
			"private",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::InvalidInput(message)) if message.starts_with("--dns-name: ")
		),
		"--dns-name was taken with a private runner: {result:?}"
	);
	setup::assert_no_writes(server).await;
	assert!(!Path::new(&config_path).exists());
}

/// Without a TTY, the settings that have a default take it, and nothing is
/// asked.
#[tokio::test]
async fn new_takes_the_defaults_without_a_tty() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, config_path) = config_dir();

	mount_workspace(server, &ids).await;
	mount_create_runner(server, &ids).await;

	let output = run_without_a_tty(
		&dir,
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
			"--exposure",
			"public-dns",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await;

	assert!(
		output.status.success(),
		"setup failed: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	assert!(
		!String::from_utf8_lossy(&output.stdout).contains(NEW_TOKEN) &&
			!String::from_utf8_lossy(&output.stderr).contains(NEW_TOKEN),
		"the output leaks the runner's token"
	);

	let config = read_config(Path::new(&config_path));
	assert_eq!(config.data.docker_swarm_listen_addr, "127.0.0.1:2377");
	assert_eq!(config.data.ingress_http_listen_port, 80);
	assert_eq!(config.data.ingress_https_listen_port, 443);
	assert_eq!(
		config.data.runner_exposure_type,
		RunnerExposureType::PublicDNS {
			dns_name: "runner.example.com".to_string()
		}
	);
}

/// Without a TTY, a setting with no default is a missing input, named by its
/// flag, and no runner is created.
#[tokio::test]
async fn new_needs_the_exposure_without_a_tty() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, config_path) = config_dir();

	mount_workspace(server, &ids).await;
	mount_create_runner(server, &ids).await;

	for (given, missing) in [
		(&[][..], "--runner-exposure-type"),
		(&["--exposure", "public-ip"][..], "--ip-address"),
		(&["--exposure", "public-dns"][..], "--dns-name"),
	] {
		let output = run_without_a_tty(
			&dir,
			setup::state(ids.workspace),
			&[
				&[
					"runner",
					"setup",
					"new",
					"test-runner",
					"-w",
					&ids.workspace.to_string(),
					"-c",
					&config_path,
				][..],
				given,
			]
			.concat(),
		)
		.await;

		let stderr = String::from_utf8_lossy(&output.stderr);
		assert!(
			!output.status.success(),
			"setup went ahead without {missing}"
		);
		assert!(
			stderr.contains("Missing a required input") && stderr.contains(missing),
			"setup failed for another reason: {stderr}"
		);
	}

	setup::assert_no_writes(server).await;
	assert!(!Path::new(&config_path).exists());
}

/// Without a TTY, `patr runner setup` can't ask which of the two to run.
#[tokio::test]
async fn setup_needs_new_or_reconnect_without_a_tty() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, _config_path) = config_dir();

	let output = run_without_a_tty(&dir, setup::state(ids.workspace), &["runner", "setup"]).await;

	let stderr = String::from_utf8_lossy(&output.stderr);
	assert!(!output.status.success(), "setup ran without a subcommand");
	assert!(
		stderr.contains("Missing a required input") && stderr.contains("new|reconnect"),
		"setup failed for another reason: {stderr}"
	);
	assert!(setup::requests(server).await.is_empty());
}

/// Without a TTY or a login, each thing `reconnect` would ask for is a
/// missing input, named by its flag.
#[tokio::test]
async fn reconnect_needs_its_inputs_without_a_tty() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, config_path) = config_dir();

	let workspace = ids.workspace.to_string();
	let runner = ids.runner.to_string();

	for (given, missing) in [
		(&[][..], "--workspace"),
		(&["-w", workspace.as_str()][..], "<RUNNER>"),
		(
			&[runner.as_str(), "-w", workspace.as_str()][..],
			"--runner-token",
		),
	] {
		let output = run_without_a_tty(
			&dir,
			AppState::default(),
			&[
				&["runner", "setup", "reconnect", "-c", &config_path][..],
				given,
			]
			.concat(),
		)
		.await;

		let stderr = String::from_utf8_lossy(&output.stderr);
		assert!(
			!output.status.success(),
			"setup went ahead without {missing}"
		);
		assert!(
			stderr.contains("Missing a required input") && stderr.contains(missing),
			"setup failed for another reason: {stderr}"
		);
	}

	assert!(setup::requests(server).await.is_empty());
	assert!(!Path::new(&config_path).exists());
}

/// On a terminal, the runner to reconnect is picked from every runner of the
/// workspace, and not only from the first page of them. Leaving the question
/// that follows changes nothing.
#[tokio::test]
async fn reconnect_lists_every_runner_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/runner", ids.workspace);
	let last = setup::uuid(0x100 + 44);

	setup::mount_pages(server, &route, 45, |page| ListRunnersForWorkspaceResponse {
		runners: page
			.map(|index| {
				WithId::new(
					setup::uuid(0x100 + index),
					Runner {
						name: format!("runner-{index}"),
						connected: true,
						last_seen: None,
						version: "0.1.0".parse().expect("valid semver"),
					},
				)
			})
			.collect(),
	})
	.await;
	mount_runner_info(server, &ids, last, "runner-44", USER_TOKEN).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["runner", "setup", "reconnect"],
	);
	let shown = terminal
		.sees("Select the runner to reconnect")
		.types("runner-44")
		.presses(Key::Enter)
		.sees("Regenerate the token of the runner `runner-44`")
		.presses(Key::Escape)
		.ends();

	assert!(shown.contains("Aborted."), "{shown}");
	assert_eq!(setup::pages_read(server, &route).await, ["0", "1", "2"]);
	setup::assert_no_writes(server).await;
}

/// What a self-hosted instance says it is.
fn self_hosted() -> DeploymentType {
	DeploymentType::SelfHosted {
		base_domain: "patr.example.com".to_string(),
	}
}

/// Mount `POST /api/workspace/{id}/runner`, which is where
/// [`setup::self_hosted`] creates [`Ids::runner`] with [`NEW_TOKEN`].
async fn mount_self_hosted_create_runner(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(format!("/api/workspace/{}/runner", ids.workspace)))
		.respond_with(setup::success(CreateRunnerResponse {
			id: OnlyId::only_id(ids.runner),
			token: NEW_TOKEN.to_string(),
		}))
		.mount(server)
		.await;
}

/// The `serverUrl` of the runner config at `config_path`, as it is in the
/// file.
fn config_server_url(config_path: &Path) -> serde_json::Value {
	serde_json::from_str::<serde_json::Value>(
		&std::fs::read_to_string(config_path).expect("failed to read the runner config"),
	)
	.expect("the runner config isn't JSON")["serverUrl"]
		.clone()
}

/// A server given with `--server` is asked what it is before the runner is
/// created, and is written into the config, which is where the runner reads
/// it from.
#[tokio::test]
async fn new_writes_the_server_it_was_given() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_self_hosted_create_runner(server, &ids).await;

	run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"--server",
			&address,
			"--token",
			USER_TOKEN,
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
			"--exposure",
			"public-dns",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await
	.expect("setup failed");

	assert_eq!(
		setup::routes(server).await,
		[
			"GET /api/info".to_string(),
			format!("POST /api/workspace/{}/runner", ids.workspace),
		]
	);
	assert_eq!(
		read_config(Path::new(&config_path)).instance,
		setup::self_hosted()
	);
	assert_eq!(config_server_url(Path::new(&config_path)), address);
}

/// Without `--server`, the runner is one of the server this machine is logged
/// in to, which is written into the config. A config for Patr Cloud has no
/// `serverUrl` at all.
#[tokio::test]
async fn new_writes_the_saved_server() {
	let ids = Ids::new();

	for (state, prefix, instance) in [
		(
			setup::self_hosted_state(ids.workspace),
			"/api",
			setup::self_hosted(),
		),
		(setup::state(ids.workspace), "", Instance::Cloud),
	] {
		let server = setup::reset().await;
		let (_dir, config_path) = config_dir();

		setup::mount_server_info(server, self_hosted()).await;
		mount_create_runner(server, &ids).await;
		mount_self_hosted_create_runner(server, &ids).await;

		run(
			state,
			&[
				"runner",
				"setup",
				"new",
				"test-runner",
				"-c",
				&config_path,
				"--exposure",
				"public-dns",
				"--dns-name",
				"runner.example.com",
			],
		)
		.await
		.expect("setup failed");

		assert_eq!(
			setup::routes(server).await,
			[
				(!instance.is_cloud()).then(|| "GET /api/info".to_string()),
				Some(format!("POST {prefix}/workspace/{}/runner", ids.workspace)),
			]
			.into_iter()
			.flatten()
			.collect::<Vec<_>>()
		);
		assert_eq!(read_config(Path::new(&config_path)).instance, instance);
		assert_eq!(
			config_server_url(Path::new(&config_path)),
			match &instance {
				Instance::Cloud => serde_json::Value::Null,
				instance => instance.to_string().into(),
			}
		);
	}
}

/// A server that isn't a self-hosted Patr gets no runner, and nothing is
/// written for it.
#[tokio::test]
async fn new_creates_nothing_on_a_server_that_is_not_self_hosted() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, DeploymentType::Cloud).await;
	mount_self_hosted_create_runner(server, &ids).await;

	let result = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"--server",
			&address,
			"--token",
			USER_TOKEN,
			"-w",
			&ids.workspace.to_string(),
			"-c",
			&config_path,
			"--exposure",
			"public-dns",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::InvalidInput(message))
				if message.starts_with(&format!("--server: {address} answered as Patr Cloud"))
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
	assert!(!Path::new(&config_path).exists());
}

/// A private runner is reached through Patr Cloud's tunnel, so a self-hosted
/// server can't have one, and the flag says why before a runner is created.
#[tokio::test]
async fn new_refuses_a_private_runner_on_a_self_hosted_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	setup::mount_server_info(server, self_hosted()).await;
	mount_self_hosted_create_runner(server, &ids).await;

	let error = run(
		setup::self_hosted_state(ids.workspace),
		&[
			"runner",
			"setup",
			"new",
			"test-runner",
			"-c",
			&config_path,
			"--runner-exposure-type",
			"private",
		],
	)
	.await
	.unwrap_err();

	assert!(matches!(&error, AppError::InvalidInput(_)), "{error:?}");
	assert_eq!(
		error.to_string(),
		"--runner-exposure-type: a private runner is reached through Patr Cloud's tunnel, which \
		 a self-hosted server doesn't have. Use `public-ip` or `public-dns`"
	);
	setup::assert_no_writes(server).await;
	assert!(!Path::new(&config_path).exists());
}

/// On a terminal, a private runner is on the list for Patr Cloud, and isn't
/// for a self-hosted server.
#[tokio::test]
async fn new_offers_a_private_runner_only_on_patr_cloud_on_a_terminal() {
	let ids = Ids::new();

	for (state, offered) in [
		(setup::state(ids.workspace), true),
		(setup::self_hosted_state(ids.workspace), false),
	] {
		let server = setup::reset().await;
		let (_dir, config_path) = config_dir();

		setup::mount_server_info(server, self_hosted()).await;

		let shown = Terminal::run(
			state,
			&[
				"runner",
				"setup",
				"new",
				"test-runner",
				"-c",
				&config_path,
				"--docker-swarm-listen-addr",
				"127.0.0.1:2377",
				"--ingress-http-listen-port",
				"80",
				"--ingress-https-listen-port",
				"443",
			],
		)
		.sees("How will deployments be reachable?")
		.presses(Key::Escape)
		.ends();

		assert!(
			shown.contains("Public IP") && shown.contains("Public DNS"),
			"{shown}"
		);
		assert_eq!(shown.contains("Private"), offered, "{shown}");
		assert!(shown.contains("Aborted."), "{shown}");
		setup::assert_no_writes(server).await;
		assert!(!Path::new(&config_path).exists());
	}
}

/// The command the dashboard of a self-hosted server shows for a machine
/// that isn't logged in: the server is asked what it is, the runner's token
/// is checked there, and the server is written into the config.
#[tokio::test]
async fn reconnect_writes_the_server_it_was_given() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_self_hosted_runner_info(server, &ids, ids.runner, "test-runner", NEW_TOKEN).await;

	run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			NEW_TOKEN,
			"--server",
			&address,
			"-c",
			&config_path,
			"--exposure",
			"public-dns",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await
	.expect("setup failed");

	assert_eq!(
		setup::routes(server).await,
		[
			"GET /api/info".to_string(),
			format!("GET /api/workspace/{}/runner/{}", ids.workspace, ids.runner),
		]
	);
	assert_eq!(
		read_config(Path::new(&config_path)).instance,
		setup::self_hosted()
	);
	assert_eq!(config_server_url(Path::new(&config_path)), address);
	assert_eq!(config_token(Path::new(&config_path)), NEW_TOKEN);
}

/// The command the dashboard of a self-hosted server shows for a machine
/// that is logged in to it, here beside a login to Patr Cloud: the login it
/// has for that server regenerates the token there.
#[tokio::test]
async fn reconnect_regenerates_the_token_with_the_login_of_its_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_self_hosted_runner_info(
		server,
		&ids,
		ids.runner,
		"test-runner",
		setup::SELF_HOSTED_TOKEN,
	)
	.await;
	Mock::given(method("POST"))
		.and(path(format!(
			"/api/workspace/{}/runner/{}/token",
			ids.workspace, ids.runner
		)))
		.and(header(
			"authorization",
			format!("Bearer {}", setup::SELF_HOSTED_TOKEN).as_str(),
		))
		.respond_with(setup::success(RegenerateRunnerTokenResponse {
			token: NEW_TOKEN.to_string(),
		}))
		.mount(server)
		.await;

	run(
		setup::state_on_both(ids.workspace, ids.workspace),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--server",
			&address,
			"-y",
			"-c",
			&config_path,
			"--exposure",
			"public-dns",
			"--dns-name",
			"runner.example.com",
		],
	)
	.await
	.expect("setup failed");

	assert_eq!(
		setup::routes(server).await,
		[
			"GET /api/info".to_string(),
			format!("GET /api/workspace/{}/runner/{}", ids.workspace, ids.runner),
			format!(
				"POST /api/workspace/{}/runner/{}/token",
				ids.workspace, ids.runner
			),
		]
	);
	assert_eq!(
		read_config(Path::new(&config_path)).instance,
		setup::self_hosted()
	);
	assert_eq!(config_token(Path::new(&config_path)), NEW_TOKEN);
}

/// Reconnecting uses the server the command talks to. A config on this host
/// for another server is another runner's: it is only replaced with `--force`,
/// and nothing is sent or written without it.
#[tokio::test]
async fn reconnect_over_a_config_for_another_server_needs_force() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	write_config_for(
		Path::new(&config_path),
		&ids,
		ids.runner,
		setup::self_hosted(),
	);
	mount_runner_info(server, &ids, ids.runner, "test-runner", NEW_TOKEN).await;

	let error = run(
		AppState::default(),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			NEW_TOKEN,
			"-c",
			&config_path,
		],
	)
	.await
	.unwrap_err();

	assert!(
		matches!(&error, AppError::RunnerError(message) if message.contains("--force")),
		"{error:?}"
	);
	assert!(setup::requests(server).await.is_empty());

	let config = read_config(Path::new(&config_path));

	assert_eq!(config.instance, setup::self_hosted());
	assert_eq!(config.api_token.0.token(), OLD_TOKEN);
}

/// The runner of another server isn't the one this machine runs, even with
/// the same IDs, so its config is only replaced with `--force`, and then as a
/// fresh one.
#[tokio::test]
async fn reconnect_treats_a_config_for_another_server_as_another_runners() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();
	let address = setup::self_hosted().to_string();
	let workspace = ids.workspace.to_string();
	let runner = ids.runner.to_string();
	let argv = [
		"runner",
		"setup",
		"reconnect",
		&runner,
		"-w",
		&workspace,
		"--runner-token",
		NEW_TOKEN,
		"--server",
		&address,
		"-c",
		&config_path,
		"--exposure",
		"public-dns",
		"--dns-name",
		"runner.example.com",
	];

	write_config(Path::new(&config_path), &ids, ids.runner);
	setup::mount_server_info(server, self_hosted()).await;
	mount_self_hosted_runner_info(server, &ids, ids.runner, "test-runner", NEW_TOKEN).await;

	let result = run(AppState::default(), &argv).await;

	assert!(
		matches!(
			&result,
			Err(AppError::RunnerError(message))
				if message.contains(&format!(
					"already runs runner `{}`, which is set up for {}",
					ids.runner,
					Instance::Cloud
				)) && message.contains("`--force` (`-f`)")
		),
		"a config for another server wasn't refused: {result:?}"
	);
	assert_eq!(setup::routes(server).await, ["GET /api/info"]);
	assert_eq!(config_token(Path::new(&config_path)), OLD_TOKEN);

	run(AppState::default(), &[&argv[..], &["-f", "-y"]].concat())
		.await
		.expect("setup failed");

	let config = read_config(Path::new(&config_path));

	assert_eq!(config.instance, setup::self_hosted());
	assert_eq!(config.api_token.0.token(), NEW_TOKEN);
	assert_eq!(config.data.ingress_http_listen_port, 80);
}

/// A login is for one server. Told to set up a runner of another, `reconnect`
/// goes on as it does without a login, and says where this machine is logged
/// in: it needs the runner's token, and the user's is never sent.
#[tokio::test]
async fn reconnect_does_not_use_a_login_for_another_server() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (dir, config_path) = config_dir();
	let address = setup::self_hosted().to_string();

	setup::mount_server_info(server, self_hosted()).await;
	mount_self_hosted_runner_info(server, &ids, ids.runner, "test-runner", USER_TOKEN).await;

	let output = run_without_a_tty(
		&dir,
		setup::state(ids.workspace),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--server",
			&address,
			"-y",
			"-c",
			&config_path,
		],
	)
	.await;
	let stderr = String::from_utf8_lossy(&output.stderr);

	assert!(!output.status.success());
	assert!(
		stderr.contains(&format!(
			"Not logged in to {address}. Run `patr login`. Logged in to: {}.",
			Instance::Cloud
		)),
		"{stderr}"
	);
	assert!(
		stderr.contains("Missing a required input") && stderr.contains("--runner-token"),
		"{stderr}"
	);
	assert_eq!(setup::routes(server).await, ["GET /api/info"]);
	assert!(
		setup::requests(server)
			.await
			.iter()
			.all(|req| !req.headers.contains_key("authorization")),
		"the saved login was sent to another server"
	);
	assert!(!Path::new(&config_path).exists());
}

/// Logged in to several servers and not told which one, `reconnect` sets up a
/// runner of none of them.
#[tokio::test]
async fn reconnect_needs_the_server_when_there_are_several() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (_dir, config_path) = config_dir();

	let result = run(
		setup::state_on_both(ids.workspace, ids.workspace),
		&[
			"runner",
			"setup",
			"reconnect",
			&ids.runner.to_string(),
			"-w",
			&ids.workspace.to_string(),
			"--runner-token",
			NEW_TOKEN,
			"-c",
			&config_path,
		],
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
	assert!(setup::requests(server).await.is_empty());
	assert!(!Path::new(&config_path).exists());
}
