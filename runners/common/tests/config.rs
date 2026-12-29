use config::{Case, Config, Environment, File, FileFormat};

use crate::prelude::*;

/// A runner config as `patr runner setup` wrote it before the self-hosted mode
/// was removed: it still carries the `mode` tag and the `bindAddress`, along
/// with the Docker runner's own keys.
const LEGACY_CONFIG: &str = r#"{
	"mode": "managed",
	"workspaceId": "6a1e0c9f5b0d4f0e8d2a4b7c9e1f3a5b",
	"runnerId": "0f9e8d7c6b5a49382716051f2e3d4c5b",
	"apiToken": "test-token",
	"database": {
		"file": "/home/ubuntu/.local/share/patr/cli/runner.docker.db",
		"connectionLimit": 10
	},
	"bindAddress": "127.0.0.1:4000",
	"dockerSwarmListenAddr": "127.0.0.1:2377",
	"ingressHttpListenPort": 80,
	"ingressHttpsListenPort": 443,
	"runnerExposureType": {
		"type": "private"
	},
	"enableIpv6": true
}"#;

/// A runner config for a self-hosted instance, as `patr runner setup` writes
/// it, without the Docker runner's own keys.
const SELF_HOSTED_CONFIG: &str = r#"{
	"serverUrl": "https://patr.example.com",
	"workspaceId": "6a1e0c9f5b0d4f0e8d2a4b7c9e1f3a5b",
	"runnerId": "0f9e8d7c6b5a49382716051f2e3d4c5b",
	"apiToken": "test-token",
	"database": {
		"file": "/home/ubuntu/.local/share/patr/cli/runner.db",
		"connectionLimit": 10
	}
}"#;

/// Reads a config the way [`RunnerSettings::parse`] does, with `environment`
/// as the variables it finds.
fn parse_with_environment(config: &str, environment: &[(&str, &str)]) -> RunnerSettings<()> {
	Config::builder()
		.add_source(File::from_str(config, FileFormat::Json))
		.add_source(
			Environment::with_prefix("PATR")
				.separator("__")
				.convert_case(Case::Camel)
				.try_parsing(true)
				.source(Some(
					environment
						.iter()
						.map(|(key, value)| (key.to_string(), value.to_string()))
						.collect(),
				)),
		)
		.build()
		.expect("the config should load with the config crate")
		.try_deserialize()
		.expect("the config should parse with the config crate")
}

/// A legacy config still parses, both through `serde_json` (what `patr runner
/// run` uses) and through the `config` crate (what [`RunnerSettings::parse`]
/// uses), with the removed keys ignored. It has no `serverUrl`, so it is for
/// Patr Cloud.
#[test]
fn legacy_config_parses() {
	let from_json = serde_json::from_str::<RunnerSettings<()>>(LEGACY_CONFIG)
		.expect("legacy config should parse with serde_json");
	let from_config = Config::builder()
		.add_source(File::from_str(LEGACY_CONFIG, FileFormat::Json))
		.build()
		.expect("legacy config should load with the config crate")
		.try_deserialize::<RunnerSettings<()>>()
		.expect("legacy config should parse with the config crate");

	for settings in [from_json, from_config] {
		assert_eq!(
			settings.workspace_id,
			Uuid::parse_str("6a1e0c9f5b0d4f0e8d2a4b7c9e1f3a5b").unwrap()
		);
		assert_eq!(
			settings.runner_id,
			Uuid::parse_str("0f9e8d7c6b5a49382716051f2e3d4c5b").unwrap()
		);
		assert_eq!(settings.api_token.0.token(), "test-token");
		assert_eq!(
			settings.database.file,
			"/home/ubuntu/.local/share/patr/cli/runner.docker.db"
		);
		assert_eq!(settings.database.connection_limit, 10);
		assert_eq!(settings.instance, Instance::Cloud);
	}
}

/// `serverUrl` is the self-hosted instance the runner connects to, through
/// `serde_json` and through the `config` crate, and the base settings keep it.
#[test]
fn server_url_is_a_self_hosted_instance() {
	let from_json = serde_json::from_str::<RunnerSettings<()>>(SELF_HOSTED_CONFIG)
		.expect("the config should parse with serde_json");
	let from_config = parse_with_environment(SELF_HOSTED_CONFIG, &[]);

	for settings in [from_json, from_config] {
		assert_eq!(
			settings.instance,
			"https://patr.example.com".parse().unwrap()
		);
		assert_eq!(settings.instance.api(), "https://patr.example.com/api");
		assert_eq!(
			settings.clone().into_base().instance,
			"https://patr.example.com".parse().unwrap()
		);
	}
}

/// `PATR__SERVER_URL` sets the instance of a config without the key, and
/// replaces the one of a config that has it.
#[test]
fn server_url_is_read_from_the_environment() {
	for config in [LEGACY_CONFIG, SELF_HOSTED_CONFIG] {
		let settings =
			parse_with_environment(config, &[("PATR__SERVER_URL", "http://localhost:4000")]);
		assert_eq!(settings.instance, "http://localhost:4000".parse().unwrap());
	}
}

/// A config for Patr Cloud is written without `serverUrl`, as every config
/// was before the key existed. One for a self-hosted instance is written with
/// it, and reads back as the same instance.
#[test]
fn server_url_is_written_for_a_self_hosted_instance_only() {
	let cloud = serde_json::from_str::<RunnerSettings<()>>(LEGACY_CONFIG).unwrap();
	let written = serde_json::to_value(&cloud).unwrap();
	assert_eq!(written.get("serverUrl"), None);

	let self_hosted = serde_json::from_str::<RunnerSettings<()>>(SELF_HOSTED_CONFIG).unwrap();
	let written = serde_json::to_value(&self_hosted).unwrap();
	assert_eq!(written["serverUrl"], "https://patr.example.com");
	assert_eq!(
		serde_json::from_value::<RunnerSettings<()>>(written)
			.unwrap()
			.instance,
		self_hosted.instance
	);
}

/// A `serverUrl` that isn't the address of a dashboard is refused, with what
/// to give in its place.
#[test]
fn server_url_with_a_path_is_refused() {
	let error = serde_json::from_str::<RunnerSettings<()>>(
		&SELF_HOSTED_CONFIG.replace("https://patr.example.com", "https://patr.example.com/api"),
	)
	.expect_err("a server URL with a path should not parse");
	assert!(
		error.to_string().contains("`https://patr.example.com`"),
		"{error}"
	);
}
