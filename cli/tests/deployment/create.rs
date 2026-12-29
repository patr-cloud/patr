//! `patr deployment create`.

use std::collections::BTreeMap;

use models::api::workspace::{container_registry::*, deployment::*};
use wiremock::{
	Mock,
	matchers::{method, path},
};

use super::*;
use crate::{
	apply::{mount_deployment_create, mount_repository_list, mount_runner, repository},
	setup,
	terminal::{Key, Terminal},
};

/// A secret an environment variable is set from.
const SECRET_ID: &str = "00000000000000000000000000000005";
/// A repository of the workspace in the Patr registry.
const REPOSITORY_NAME: &str = "backend";
/// The ID of [`REPOSITORY_NAME`].
const REPOSITORY_ID: &str = "00000000000000000000000000000006";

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

/// An image in another registry is sent as `external`, with its registry and
/// its name.
#[tokio::test]
async fn sends_an_image_in_another_registry_as_external() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_deployment_create(server, ids.workspace, ids.deployment).await;

	create(&["--tag", "1.27"]).await.unwrap();

	let body = setup::sole_body::<serde_json::Value>(
		server,
		"POST",
		&format!("/workspace/{}/deployment", ids.workspace),
	)
	.await;

	assert_eq!(body["registryType"], "external");
	assert_eq!(body["registry"], "docker.io");
	assert_eq!(body["imageName"], "nginx");
	assert_eq!(body["imageTag"], "1.27");
	assert!(body.get("repositoryId").is_none(), "{body}");
}

/// A repository of the Patr registry is sent as `internal`, by its ID and
/// without a registry, whether it is given with `--repository` or as an image
/// that starts with the Patr registry, with the workspace's ID or without.
#[tokio::test]
async fn sends_a_repository_of_the_patr_registry_as_internal() {
	let ids = Ids::new();
	let runner = ids.runner.to_string();
	let with_the_workspace = format!("registry.patr.cloud/{}/{REPOSITORY_NAME}:v2", ids.workspace);
	let without_it = format!("registry.patr.cloud/{REPOSITORY_NAME}:v2");

	for image in [
		&[
			"--registry",
			"registry.patr.cloud",
			"--repository",
			REPOSITORY_NAME,
			"--tag",
			"v2",
		][..],
		&["--image", with_the_workspace.as_str()][..],
		&["--image", without_it.as_str()][..],
	] {
		let server = setup::reset().await;

		mount_deployment_create(server, ids.workspace, ids.deployment).await;
		mount_repository_list(
			server,
			ids.workspace,
			Uuid::parse_str(REPOSITORY_ID).unwrap(),
			REPOSITORY_NAME,
		)
		.await;

		setup::run(
			setup::state(ids.workspace),
			&[
				&[
					"deployment",
					"create",
					DEPLOYMENT_NAME,
					"--runner",
					runner.as_str(),
				][..],
				image,
			]
			.concat(),
		)
		.await
		.unwrap();

		let body = setup::sole_body::<serde_json::Value>(
			server,
			"POST",
			&format!("/workspace/{}/deployment", ids.workspace),
		)
		.await;

		assert_eq!(body["registryType"], "internal", "{image:?}");
		assert_eq!(body["repositoryId"], REPOSITORY_ID, "{image:?}");
		assert_eq!(body["imageTag"], "v2", "{image:?}");
		assert!(
			body.get("registry").is_none() && body.get("imageName").is_none(),
			"{image:?} sent {body}"
		);
	}
}

/// The Patr registry takes a repository and never an image, and a repository
/// is only ever in the Patr registry.
#[tokio::test]
async fn refuses_an_image_that_does_not_go_with_its_registry() {
	let ids = Ids::new();
	let runner = ids.runner.to_string();

	for (image, message) in [
		(
			&["--registry", "registry.patr.cloud"][..],
			"--repository is needed with the registry `registry.patr.cloud`",
		),
		(
			&[
				"--registry",
				"docker.io",
				"--repository",
				REPOSITORY_ID,
				"--image",
				"nginx",
			][..],
			"--repository need --registry to be `registry.patr.cloud`",
		),
		(
			&[
				"--registry",
				"docker.io",
				"--image",
				"nginx",
				"--deploy-on-push",
			][..],
			"Only Patr's in-build registry (--registry registry.patr.cloud) supports \
			 --deploy-on-push",
		),
	] {
		let server = setup::reset().await;

		let error = setup::run_unattended(
			setup::state(ids.workspace),
			&[
				&[
					"deployment",
					"create",
					DEPLOYMENT_NAME,
					"--runner",
					runner.as_str(),
				][..],
				image,
			]
			.concat(),
		)
		.await
		.unwrap_err();

		assert!(
			matches!(&error, AppError::InvalidInput(given) if given == message),
			"{image:?} ended with {error:?}"
		);
		setup::assert_no_writes(server).await;
	}
}

/// On a self-hosted server the Patr registry is the server's own, which is
/// what the messages name, and Patr Cloud's is a registry like any other.
#[tokio::test]
async fn names_the_registry_of_a_self_hosted_server_as_the_patr_registry() {
	let ids = Ids::new();
	let runner = ids.runner.to_string();
	let registry = setup::self_hosted().registry();

	for (image, message) in [
		(
			&["--registry", registry.as_str()][..],
			format!("--repository is needed with the registry `{registry}`"),
		),
		(
			&[
				"--registry",
				"registry.patr.cloud",
				"--repository",
				REPOSITORY_ID,
			][..],
			format!("--repository need --registry to be `{registry}`"),
		),
		(
			&[
				"--registry",
				"registry.patr.cloud",
				"--image",
				"acme/backend",
				"--deploy-on-push",
			][..],
			format!(
				"Only Patr's in-build registry (--registry {registry}) supports --deploy-on-push"
			),
		),
	] {
		let server = setup::reset().await;

		let error = setup::run_unattended(
			setup::self_hosted_state(ids.workspace),
			&[
				&[
					"deployment",
					"create",
					DEPLOYMENT_NAME,
					"--runner",
					runner.as_str(),
				][..],
				image,
			]
			.concat(),
		)
		.await
		.unwrap_err();

		assert!(
			matches!(&error, AppError::InvalidInput(given) if *given == message),
			"{image:?} ended with {error:?}"
		);
		setup::assert_no_writes(server).await;
	}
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
		DeploymentRegistry::External {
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

/// On a terminal, an image in the Patr registry is a repository picked from
/// the workspace's, and is sent as one. Its tag is asked for with `latest` to
/// edit.
#[tokio::test]
async fn picks_a_repository_of_the_patr_registry_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let repository_id = Uuid::parse_str(REPOSITORY_ID).unwrap();

	mount_deployment_create(server, ids.workspace, ids.deployment).await;
	mount_runner(server, ids.workspace, ids.runner).await;
	mount_repository_list(server, ids.workspace, repository_id, REPOSITORY_NAME).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&[
			"deployment",
			"create",
			DEPLOYMENT_NAME,
			"--port",
			"8080:http",
			"--env",
			"MODE=prod",
			"--no-deploy-on-create",
		],
	);
	terminal
		.sees("Where is the image?")
		.sees("Patr registry")
		.presses(Key::Enter)
		.sees("? Repository")
		.sees(REPOSITORY_NAME)
		.presses(Key::Enter)
		.sees("? Tag")
		.presses(Key::Enter)
		.sees("? Runner")
		.presses(Key::Enter)
		.ends();

	let body = setup::sole_body::<CreateDeploymentRequest>(
		server,
		"POST",
		&format!("/workspace/{}/deployment", ids.workspace),
	)
	.await;

	assert_eq!(
		body.registry,
		DeploymentRegistry::Internal { repository_id }
	);
	assert_eq!(body.image_tag, "latest");
	assert_eq!(body.runner, ids.runner);
}

/// On a self-hosted server, the server's own registry is the Patr registry,
/// given as `--registry` or as what `--image` starts with. The API is sent
/// the repository either way, since it names the Patr registry the same on
/// every server.
#[tokio::test]
async fn reads_the_registry_of_a_self_hosted_server_as_the_patr_registry() {
	let ids = Ids::new();
	let repository_id = setup::uuid(6);
	let registry = setup::self_hosted().registry();
	let route = format!("/api/workspace/{}/deployment", ids.workspace);
	let runner = ids.runner.to_string();

	for image in [
		&[
			"--registry",
			&registry,
			"--repository",
			"backend",
			"--tag",
			"v2",
		][..],
		&[
			"--image",
			&format!("{registry}/{}/backend:v2", ids.workspace),
		][..],
	] {
		let server = setup::reset().await;

		setup::mount_pages(
			server,
			&format!("/api/workspace/{}/container-registry", ids.workspace),
			1,
			move |page| ListContainerRepositoriesResponse {
				repositories: page
					.map(|_| WithId::new(repository_id, repository("backend")))
					.collect(),
			},
		)
		.await;
		Mock::given(method("POST"))
			.and(path(route.clone()))
			.respond_with(setup::success(CreateDeploymentResponse {
				id: OnlyId::only_id(ids.deployment),
			}))
			.mount(server)
			.await;

		setup::run(
			setup::self_hosted_state(ids.workspace),
			&[
				&[
					"deployment",
					"create",
					DEPLOYMENT_NAME,
					"--runner",
					runner.as_str(),
				][..],
				image,
			]
			.concat(),
		)
		.await
		.expect("creating the deployment failed");

		let body = setup::sole_body::<CreateDeploymentRequest>(server, "POST", &route).await;

		assert_eq!(
			body.registry,
			DeploymentRegistry::Internal { repository_id },
			"{image:?}"
		);
		assert_eq!(body.image_tag, "v2", "{image:?}");
	}
}
