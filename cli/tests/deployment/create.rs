//! `patr deployment create`.

use std::collections::BTreeMap;

use models::api::workspace::deployment::*;
use wiremock::{
	Mock,
	matchers::{method, path},
};

use super::*;
use crate::{
	apply::mount_runner,
	setup,
	terminal::{Key, Terminal},
};

/// A secret an environment variable is set from.
const SECRET_ID: &str = "00000000000000000000000000000005";

/// Run `patr deployment create` for an image on Docker Hub that exposes port
/// 8080, with `extra` after it.
async fn create(extra: &[&str]) -> Result<Output<serde_json::Value>, AppError> {
	let ids = Ids::new();
	let runner = ids.runner.to_string();

	setup::run(
		setup::state(ids.workspace),
		&[
			&[
				"deployment",
				"create",
				DEPLOYMENT_NAME,
				"--registry",
				"docker.io",
				"--image",
				"nginx",
				"--runner",
				runner.as_str(),
				"--port",
				"8080:http",
			][..],
			extra,
		]
		.concat(),
	)
	.await
}

#[tokio::test]
async fn sends_everything_it_was_given() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/deployment", ids.workspace);

	Mock::given(method("POST"))
		.and(path(route.clone()))
		.respond_with(setup::success(CreateDeploymentResponse {
			id: OnlyId::only_id(ids.deployment),
		}))
		.expect(1)
		.mount(server)
		.await;

	let env_file = setup::config_file(
		"# a comment\n\nexport FROM_FILE=\"quoted\" # after quotes\nPLAIN = bare # after a value\nSHARED=file\nTOKEN=file\n",
	);
	let config = setup::config_file("server {}\n");

	create(&[
		"--env",
		"SHARED=flag",
		"--env-secret",
		&format!("TOKEN={SECRET_ID}"),
		"--env-file",
		&env_file.path().display().to_string(),
		"--startup-probe-port",
		"8080",
		"--startup-probe-path",
		"/ready",
		"--liveness-probe-port",
		"8080",
		"--liveness-probe-path",
		"/live",
		"--config-mount",
		&format!("/etc/nginx.conf={}", config.path().display()),
		"--volume",
		"/data",
	])
	.await
	.unwrap();

	server.verify().await;

	assert_eq!(
		setup::sole_body::<CreateDeploymentRequest>(server, "POST", &route)
			.await
			.running_details,
		DeploymentRunningDetails {
			deploy_on_push: false,
			min_horizontal_scale: 1,
			max_horizontal_scale: 1,
			ports: BTreeMap::from([(StringifiedU16::new(8080), ExposedPortType::Http)]),
			environment_variables: BTreeMap::from([
				(
					"FROM_FILE".to_string(),
					EnvironmentVariableValue::String("quoted".to_string()),
				),
				(
					"PLAIN".to_string(),
					EnvironmentVariableValue::String("bare".to_string()),
				),
				(
					"SHARED".to_string(),
					EnvironmentVariableValue::String("flag".to_string()),
				),
				(
					"TOKEN".to_string(),
					EnvironmentVariableValue::Secret {
						from_secret: Uuid::parse_str(SECRET_ID).unwrap(),
					},
				),
			]),
			startup_probe: Some(DeploymentProbe {
				port: 8080,
				path: "/ready".to_string(),
			}),
			liveness_probe: Some(DeploymentProbe {
				port: 8080,
				path: "/live".to_string(),
			}),
			config_mounts: BTreeMap::from([(
				"/etc/nginx.conf".to_string(),
				Base64String::from_string("server {}\n".to_string()),
			)]),
			volumes: BTreeMap::from([("/data".to_string(), VolumeConfig {})]),
		}
	);
}

#[tokio::test]
async fn refuses_a_variable_that_is_set_twice() {
	let server = setup::reset().await;

	let error = create(&[
		"--env",
		"TOKEN=plain",
		"--env-secret",
		&format!("TOKEN={SECRET_ID}"),
	])
	.await
	.unwrap_err();

	assert!(matches!(
		error,
		AppError::InvalidInput(message)
			if message == "`TOKEN` is set by both --env and --env-secret"
	));
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn refuses_a_probe_of_a_port_that_is_not_exposed() {
	let server = setup::reset().await;

	let error = create(&[
		"--startup-probe-port",
		"9000",
		"--startup-probe-path",
		"/ready",
	])
	.await
	.unwrap_err();

	assert!(matches!(
		error,
		AppError::InvalidInput(message)
			if message == "--startup-probe-port: 9000 isn't one of the ports given with --port"
	));
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn names_the_line_of_an_env_file_that_cannot_be_read() {
	let server = setup::reset().await;
	let env_file = setup::config_file("FIRST=1\nnot a variable\n");

	let error = create(&["--env-file", &env_file.path().display().to_string()])
		.await
		.unwrap_err();

	let AppError::InvalidInput(message) = error else {
		panic!("expected an invalid input, got {error:?}");
	};

	assert!(message.starts_with(&format!(
		"--env-file: line 2 of `{}` isn't a `KEY=VALUE`",
		env_file.path().display()
	)));
	assert!(!message.contains("not a variable"));
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn wait_reads_the_status_until_it_is_running() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("POST"))
		.and(path(format!("/workspace/{}/deployment", ids.workspace)))
		.respond_with(setup::success(CreateDeploymentResponse {
			id: OnlyId::only_id(ids.deployment),
		}))
		.expect(1)
		.mount(server)
		.await;
	mount_status(
		server,
		&ids,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		Some(1),
	)
	.await;
	mount_status(
		server,
		&ids,
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		None,
	)
	.await;

	assert_eq!(
		create(&["--wait"]).await.unwrap().text,
		format!(
			"Deployment `my-app` created with ID `{}`, and is running",
			ids.deployment
		)
	);
	assert_eq!(status_reads(server, &ids).await, 2);
	server.verify().await;
}

#[tokio::test]
async fn wait_needs_the_deployment_to_be_started() {
	let server = setup::reset().await;

	let output = create(&["--wait", "--no-deploy-on-create"]).await;

	assert!(
		matches!(
			&output,
			Err(AppError::InvalidInput(message)) if message.starts_with("--wait: ")
		),
		"--wait was taken with --no-deploy-on-create: {output:?}"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, a deployment is asked for a question at a time: its name,
/// where its image is and the image itself, whose tag isn't asked for when
/// the image names it, the runner, the ports until an empty answer, the
/// variables on a list, and whether to start it.
#[tokio::test]
async fn asks_for_the_deployment_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/deployment", ids.workspace);

	Mock::given(method("POST"))
		.and(path(route.clone()))
		.respond_with(setup::success(CreateDeploymentResponse {
			id: OnlyId::only_id(ids.deployment),
		}))
		.mount(server)
		.await;
	mount_runner(server, ids.workspace, ids.runner).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["deployment", "create"]);
	let shown = terminal
		.sees("? Name")
		.answers(DEPLOYMENT_NAME)
		.sees("Where is the image?")
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("? Image")
		.answers("nginx:1.27")
		.sees("? Runner")
		.presses(Key::Enter)
		.sees("HTTP port to expose (empty for none)")
		.answers("8080")
		.sees("Another HTTP port to expose")
		.answers("")
		.sees("+ Add one")
		.presses(Key::Enter)
		.sees("Variable name")
		.answers("MODE")
		.sees("Value of MODE")
		.answers("prod")
		.sees("MODE=prod")
		.presses(Key::Down)
		.presses(Key::Down)
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("Start the deployment now?")
		.answers("n")
		.ends();

	let body = setup::sole_body::<CreateDeploymentRequest>(server, "POST", &route).await;

	assert_eq!(body.name, DEPLOYMENT_NAME);
	assert_eq!(
		body.registry,
		DeploymentRegistry::ExternalRegistry {
			registry: "docker.io".to_string(),
			image_name: "nginx".to_string(),
		}
	);
	assert_eq!(body.image_tag, "1.27");
	assert_eq!(body.runner, ids.runner);
	assert_eq!(
		body.running_details.ports,
		BTreeMap::from([(StringifiedU16::new(8080), ExposedPortType::Http)])
	);
	assert_eq!(
		body.running_details.environment_variables,
		BTreeMap::from([(
			"MODE".to_string(),
			EnvironmentVariableValue::String("prod".to_string()),
		)])
	);
	assert!(!body.deploy_on_create);
	assert!(!shown.contains("Monitor the deployment"), "{shown}");
}
