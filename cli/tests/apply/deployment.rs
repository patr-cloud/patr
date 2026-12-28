//! `patr apply` against deployment resources.
//!
//! The update route takes the whole object and rewrites every field, so these
//! tests mostly assert on the exact body the CLI sends — that is where the
//! "apply reverts things the config file doesn't mention" class of bug lives.

use cli::prelude::*;
use models::api::workspace::deployment::*;

use super::*;
use crate::setup;

/// A config file describing the deployment the tests operate on. Note it says
/// nothing about machine types or volumes — the IaaC schema has no such
/// fields.
const CONFIG: &str = r#"
- type: Deployment
  name: "test-deployment"
  image: "docker.io/library/nginx:1.27"
  runner: "test-runner"
  deploy_on_push: false
  min_horizontal_scale: 2
  max_horizontal_scale: 5
  ports:
    8080: http
  env:
    LOG_LEVEL: debug
"#;

/// Fixed IDs so assertions can name them.
struct Ids {
	workspace: Uuid,
	runner: Uuid,
	deployment: Uuid,
	/// The machine type the existing deployment runs on.
	machine_type: Uuid,
	/// The machine type `ListAllDeploymentMachineType` returns first.
	other_machine_type: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: Uuid::parse_str("00000000000000000000000000000001").unwrap(),
			runner: Uuid::parse_str("00000000000000000000000000000002").unwrap(),
			deployment: Uuid::parse_str("00000000000000000000000000000003").unwrap(),
			machine_type: Uuid::parse_str("00000000000000000000000000000005").unwrap(),
			other_machine_type: Uuid::parse_str("00000000000000000000000000000006").unwrap(),
		}
	}
}

/// Mount everything the update path reads, for a deployment that already
/// exists with a volume attached and a non-list-first machine type.
async fn mount_existing(ids: &Ids) -> &'static wiremock::MockServer {
	let server = setup::reset().await;

	let existing = WithId::new(
		ids.deployment,
		external_deployment("test-deployment", ids.runner, ids.machine_type, "1.26"),
	);

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_machine_types(
		server,
		ids.workspace,
		ids.other_machine_type,
		ids.machine_type,
	)
	.await;
	mount_deployment_list(server, ids.workspace, vec![existing.clone()]).await;
	mount_deployment_info(
		server,
		ids.workspace,
		existing,
		running_details_with_volume(),
	)
	.await;
	mount_deployment_update(server, ids.workspace, ids.deployment).await;

	server
}

/// [`CONFIG`] with `image` as the deployment's image.
fn config_with_image(image: &str) -> String {
	CONFIG.replace("docker.io/library/nginx:1.27", image)
}

/// Mount what an apply reads and writes where [`setup::self_hosted`] has it,
/// under `/api`: the runner, the machine types, `existing` as the workspace's
/// one deployment, if it has one, and `my-app` as its one repository. A
/// workspace with the deployment takes its update, and one without it takes
/// its create.
async fn mount_self_hosted(
	ids: &Ids,
	repository_id: Uuid,
	existing: Option<Deployment>,
) -> &'static wiremock::MockServer {
	let server = setup::reset().await;
	let workspace = format!("/workspace/{}", ids.workspace);
	let existing = existing.map(|existing| WithId::new(ids.deployment, existing));

	Mock::given(method("GET"))
		.and(path(format!("/api{workspace}/runner")))
		.respond_with(setup::success_list(
			ListRunnersForWorkspaceResponse {
				runners: vec![WithId::new(
					ids.runner,
					Runner {
						name: RUNNER_NAME.to_string(),
						connected: true,
						last_seen: None,
						version: "0.1.0".parse().expect("valid semver"),
					},
				)],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(format!("/api{workspace}/container-registry")))
		.respond_with(setup::success_list(
			ListContainerRepositoriesResponse {
				repositories: vec![WithId::new(repository_id, repository("my-app"))],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(format!("/api{workspace}/deployment")))
		.respond_with(setup::success_list(
			ListDeploymentResponse {
				deployments: existing.iter().cloned().collect(),
			},
			existing.iter().count(),
		))
		.mount(server)
		.await;
	setup::mount_self_hosted(
		server,
		&format!("{workspace}/deployment/machine-type"),
		ListAllDeploymentMachineTypeResponse {
			machine_types: vec![WithId::new(
				ids.other_machine_type,
				DeploymentMachineType {
					cpu_count: 1,
					memory_count: 4,
				},
			)],
		},
	)
	.await;

	match existing {
		Some(existing) => {
			setup::mount_self_hosted(
				server,
				&format!("{workspace}/deployment/{}", ids.deployment),
				GetDeploymentInfoResponse {
					deployment: existing,
					running_details: running_details_with_volume(),
				},
			)
			.await;
			Mock::given(method("PATCH"))
				.and(path(format!(
					"/api{workspace}/deployment/{}",
					ids.deployment
				)))
				.respond_with(setup::success(UpdateDeploymentResponse))
				.mount(server)
				.await;
		}
		None => {
			Mock::given(method("POST"))
				.and(path(format!("/api{workspace}/deployment")))
				.respond_with(setup::success(CreateDeploymentResponse {
					id: OnlyId::only_id(ids.deployment),
				}))
				.mount(server)
				.await;
		}
	}

	server
}

/// The regression this whole change exists for: applying a config file that
/// says nothing about volumes must not detach them, and must not move the
/// deployment onto a different machine type.
#[tokio::test]
async fn update_preserves_volumes_and_machine_type() {
	let ids = Ids::new();
	let server = mount_existing(&ids).await;

	apply(setup::state(ids.workspace), CONFIG, &[])
		.await
		.expect("apply failed");

	let body = setup::sole_body::<UpdateDeploymentRequest>(
		server,
		"PATCH",
		&format!("/workspace/{}/deployment/{}", ids.workspace, ids.deployment),
	)
	.await;

	assert_eq!(
		body.running_details.volumes,
		running_details_with_volume().volumes,
		"apply detached the volume the config file doesn't describe"
	);
	assert_eq!(
		body.machine_type, ids.machine_type,
		"apply moved the deployment off its machine type"
	);
}

/// Everything the config file *does* declare is applied verbatim.
#[tokio::test]
async fn update_applies_declared_fields() {
	let ids = Ids::new();
	let server = mount_existing(&ids).await;

	apply(setup::state(ids.workspace), CONFIG, &[])
		.await
		.expect("apply failed");

	let body = setup::sole_body::<UpdateDeploymentRequest>(
		server,
		"PATCH",
		&format!("/workspace/{}/deployment/{}", ids.workspace, ids.deployment),
	)
	.await;

	assert_eq!(body.name, "test-deployment");
	assert_eq!(body.image_tag, "1.27", "the new image tag wasn't applied");
	assert_eq!(body.runner, ids.runner);
	assert!(!body.running_details.deploy_on_push);
	assert_eq!(body.running_details.min_horizontal_scale, 2);
	assert_eq!(body.running_details.max_horizontal_scale, 5);
	assert_eq!(
		body.running_details.ports,
		[(StringifiedU16::new(8080), ExposedPortType::Http)]
			.into_iter()
			.collect()
	);
	assert_eq!(
		body.running_details
			.environment_variables
			.get("LOG_LEVEL")
			.and_then(EnvironmentVariableValue::value)
			.map(String::as_str),
		Some("debug")
	);
}

/// Applying the same file twice must send the same thing both times.
#[tokio::test]
async fn update_is_idempotent() {
	let ids = Ids::new();
	let server = mount_existing(&ids).await;
	let state = setup::state(ids.workspace);

	apply(state.clone(), CONFIG, &[])
		.await
		.expect("first apply failed");
	apply(state, CONFIG, &[])
		.await
		.expect("second apply failed");

	let update_path = format!("/workspace/{}/deployment/{}", ids.workspace, ids.deployment);
	let bodies = setup::requests(server)
		.await
		.into_iter()
		.filter(|req| req.method.as_str() == "PATCH" && req.url.path() == update_path)
		.map(|req| req.body_json::<serde_json::Value>().unwrap())
		.collect::<Vec<_>>();

	assert_eq!(bodies.len(), 2, "expected two updates");
	assert_eq!(bodies[0], bodies[1], "apply isn't idempotent");
}

/// The update route has no registry field, so a config file that moves the
/// image to another registry has to fail loudly rather than silently applying
/// only the tag.
#[tokio::test]
async fn update_rejects_a_registry_change() {
	let ids = Ids::new();
	let server = setup::reset().await;

	// The deployment is on ghcr.io; the config file says docker.io.
	let existing = WithId::new(
		ids.deployment,
		Deployment {
			registry: DeploymentRegistry::External {
				registry: "ghcr.io".to_string(),
				image_name: "library/nginx".to_string(),
			},
			..external_deployment("test-deployment", ids.runner, ids.machine_type, "1.26")
		},
	);

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_list(server, ids.workspace, vec![existing.clone()]).await;
	mount_deployment_info(
		server,
		ids.workspace,
		existing,
		running_details_with_volume(),
	)
	.await;
	mount_deployment_update(server, ids.workspace, ids.deployment).await;

	let error = apply(setup::state(ids.workspace), CONFIG, &[])
		.await
		.expect_err("apply should have rejected the registry change");

	let message = error.to_string();
	assert!(
		message.contains("ghcr.io") && message.contains("docker.io"),
		"the error should name both registries, got: {message}"
	);

	setup::assert_no_writes(server).await;
}

/// A Patr-registry deployment is named in the error the way a user would write
/// it — `registry/workspace/repository`, not the repository's UUID.
#[tokio::test]
async fn registry_change_error_spells_out_a_patr_repository() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let repository_id = Uuid::parse_str("00000000000000000000000000000007").unwrap();

	// The deployment is on Patr's registry; the config file says docker.io.
	let existing = WithId::new(
		ids.deployment,
		Deployment {
			registry: DeploymentRegistry::Internal { repository_id },
			..external_deployment("test-deployment", ids.runner, ids.machine_type, "1.26")
		},
	);

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_list(server, ids.workspace, vec![existing.clone()]).await;
	mount_deployment_info(
		server,
		ids.workspace,
		existing,
		running_details_with_volume(),
	)
	.await;
	mount_repository_info(server, ids.workspace, repository_id, "my-app").await;

	let error = apply(setup::state(ids.workspace), CONFIG, &[])
		.await
		.expect_err("apply should have rejected the registry change");

	let message = error.to_string();
	assert!(
		message.contains(&format!("registry.patr.cloud/{}/my-app", ids.workspace)),
		"the Patr registry should be spelled out as registry/workspace/repository, got: {message}"
	);
	assert!(
		!message.contains(&repository_id.to_string()),
		"the repository UUID shouldn't leak into the message, got: {message}"
	);

	setup::assert_no_writes(server).await;
}

/// A Patr image is written `registry.patr.cloud/{workspace}/{repo}`, but a
/// repository's name is only the part after the workspace — the workspace
/// segment has to be stripped before looking it up.
#[tokio::test]
async fn patr_image_resolves_the_repository_after_the_workspace() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let repository_id = Uuid::parse_str("00000000000000000000000000000007").unwrap();

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_machine_types(
		server,
		ids.workspace,
		ids.other_machine_type,
		ids.machine_type,
	)
	.await;
	mount_deployment_list(server, ids.workspace, vec![]).await;
	mount_repository_list(server, ids.workspace, repository_id, "my-app").await;
	mount_deployment_create(server, ids.workspace, ids.deployment).await;

	let config = CONFIG.replace(
		r#"image: "docker.io/library/nginx:1.27""#,
		&format!(
			r#"image: "registry.patr.cloud/{}/my-app:1.27""#,
			ids.workspace
		),
	);

	apply(setup::state(ids.workspace), &config, &[])
		.await
		.expect("apply failed");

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
	assert_eq!(body.image_tag, "1.27");
}

/// An image belonging to another workspace can't be resolved here, and saying
/// so beats letting the repository lookup fail with a confusing name.
#[tokio::test]
async fn patr_image_from_another_workspace_is_rejected() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let other_workspace = Uuid::parse_str("000000000000000000000000000000ff").unwrap();
	let repository_id = Uuid::parse_str("00000000000000000000000000000007").unwrap();

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_list(server, ids.workspace, vec![]).await;
	mount_repository_list(server, ids.workspace, repository_id, "my-app").await;

	let config = CONFIG.replace(
		r#"image: "docker.io/library/nginx:1.27""#,
		&format!(r#"image: "registry.patr.cloud/{other_workspace}/my-app:1.27""#),
	);

	let error = apply(setup::state(ids.workspace), &config, &[])
		.await
		.expect_err("apply should have rejected another workspace's image");

	let message = error.to_string();
	assert!(
		message.contains(&other_workspace.to_string()) &&
			message.contains(&ids.workspace.to_string()),
		"the error should name both workspaces, got: {message}"
	);

	setup::assert_no_writes(server).await;
}

/// Repository names can contain slashes, so a leading segment that isn't a
/// workspace ID stays part of the name.
#[tokio::test]
async fn patr_image_keeps_a_slashed_repository_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let repository_id = Uuid::parse_str("00000000000000000000000000000007").unwrap();

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_machine_types(
		server,
		ids.workspace,
		ids.other_machine_type,
		ids.machine_type,
	)
	.await;
	mount_deployment_list(server, ids.workspace, vec![]).await;
	mount_repository_list(server, ids.workspace, repository_id, "team/my-app").await;
	mount_deployment_create(server, ids.workspace, ids.deployment).await;

	let config = CONFIG.replace(
		r#"image: "docker.io/library/nginx:1.27""#,
		r#"image: "registry.patr.cloud/team/my-app:1.27""#,
	);

	apply(setup::state(ids.workspace), &config, &[])
		.await
		.expect("apply failed");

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
}

/// A self-hosted instance serves the registry on its own host, so an image
/// there is one in the Patr registry, with the workspace in its path or
/// without it. The API is sent the repository each time.
#[tokio::test]
async fn self_hosted_host_is_read_as_the_patr_registry() {
	let ids = Ids::new();
	let repository_id = setup::uuid(7);
	let host = setup::self_hosted().registry();

	for image in [
		format!("{host}/{}/my-app:1.27", ids.workspace),
		format!("{host}/my-app:1.27"),
	] {
		let server = mount_self_hosted(&ids, repository_id, None).await;

		apply(
			setup::self_hosted_state(ids.workspace),
			&config_with_image(&image),
			&[],
		)
		.await
		.expect("apply failed");

		let body = setup::sole_body::<CreateDeploymentRequest>(
			server,
			"POST",
			&format!("/api/workspace/{}/deployment", ids.workspace),
		)
		.await;

		assert_eq!(
			body.registry,
			DeploymentRegistry::Internal { repository_id },
			"{image}"
		);
		assert_eq!(body.image_tag, "1.27", "{image}");
	}
}

/// Another workspace's image on the instance's own host is refused.
#[tokio::test]
async fn self_hosted_image_from_another_workspace_is_rejected() {
	let ids = Ids::new();
	let server = mount_self_hosted(&ids, setup::uuid(7), None).await;

	let other_workspace = setup::uuid(255);
	let host = setup::self_hosted().registry();

	let error = apply(
		setup::self_hosted_state(ids.workspace),
		&config_with_image(&format!("{host}/{other_workspace}/my-app:1.27")),
		&[],
	)
	.await
	.expect_err("apply should have rejected another workspace's image");

	let message = error.to_string();
	assert!(
		message.contains(&other_workspace.to_string()) &&
			message.contains(&ids.workspace.to_string()),
		"the error should name both workspaces, got: {message}"
	);

	setup::assert_no_writes(server).await;
}

/// Only the instance's own host is the Patr registry there. An image on any
/// other registry, Patr Cloud's among them, is an external one, and no
/// repository is looked up for it.
#[tokio::test]
async fn self_hosted_keeps_another_registry_external() {
	let ids = Ids::new();
	let workspace = format!("/api/workspace/{}", ids.workspace);

	for registry in ["ghcr.io", "localhost:5000", "registry.patr.cloud"] {
		let server = mount_self_hosted(&ids, setup::uuid(7), None).await;

		apply(
			setup::self_hosted_state(ids.workspace),
			&config_with_image(&format!("{registry}/acme/my-app:1.27")),
			&[],
		)
		.await
		.expect("apply failed");

		let body = setup::sole_body::<CreateDeploymentRequest>(
			server,
			"POST",
			&format!("{workspace}/deployment"),
		)
		.await;

		assert_eq!(
			body.registry,
			DeploymentRegistry::External {
				registry: registry.to_string(),
				image_name: "acme/my-app".to_string(),
			}
		);
		assert_eq!(body.image_tag, "1.27", "{registry}");
		assert!(
			!setup::routes(server)
				.await
				.contains(&format!("GET {workspace}/container-registry")),
			"a repository was looked up for an image on {registry}"
		);
	}
}

/// A deployment's registry is compared as the API names it, so a file that
/// names the instance's own host for a deployment in the Patr registry moves
/// it nowhere, and the update goes through.
#[tokio::test]
async fn self_hosted_update_on_its_own_host_is_not_a_registry_change() {
	let ids = Ids::new();
	let repository_id = setup::uuid(7);
	let host = setup::self_hosted().registry();

	let server = mount_self_hosted(
		&ids,
		repository_id,
		Some(Deployment {
			registry: DeploymentRegistry::Internal { repository_id },
			..external_deployment("test-deployment", ids.runner, ids.machine_type, "1.26")
		}),
	)
	.await;

	apply(
		setup::self_hosted_state(ids.workspace),
		&config_with_image(&format!("{host}/{}/my-app:1.27", ids.workspace)),
		&[],
	)
	.await
	.expect("apply failed");

	let body = setup::sole_body::<UpdateDeploymentRequest>(
		server,
		"PATCH",
		&format!(
			"/api/workspace/{}/deployment/{}",
			ids.workspace, ids.deployment
		),
	)
	.await;

	assert_eq!(body.image_tag, "1.27", "the new image tag wasn't applied");
}

/// The error for a registry change names a Patr image by the path it has on
/// the instance, which is on the instance's own host there.
#[tokio::test]
async fn self_hosted_registry_change_error_spells_out_its_own_host() {
	let ids = Ids::new();
	let repository_id = setup::uuid(7);
	let host = setup::self_hosted().registry();

	// The deployment is on the Patr registry; the config file says docker.io.
	let server = mount_self_hosted(
		&ids,
		repository_id,
		Some(Deployment {
			registry: DeploymentRegistry::Internal { repository_id },
			..external_deployment("test-deployment", ids.runner, ids.machine_type, "1.26")
		}),
	)
	.await;
	setup::mount_self_hosted(
		server,
		&format!(
			"/workspace/{}/container-registry/{repository_id}",
			ids.workspace
		),
		GetContainerRepositoryInfoResponse {
			repository: repository("my-app"),
		},
	)
	.await;

	let error = apply(setup::self_hosted_state(ids.workspace), CONFIG, &[])
		.await
		.expect_err("apply should have rejected the registry change");

	let message = error.to_string();
	assert!(
		message.contains(&format!("{host}/{}/my-app", ids.workspace)),
		"the Patr registry should be spelled out on the instance's host, got: {message}"
	);
	assert!(
		!message.contains("registry.patr.cloud"),
		"the image isn't at Patr Cloud's registry, got: {message}"
	);

	setup::assert_no_writes(server).await;
}

/// A dry run on a self-hosted instance looks up the repository of an image on
/// its host, as it resolves every reference, and writes nothing. The instance
/// is the one `--server` names, whichever one the saved login is for.
#[tokio::test]
async fn self_hosted_dry_run_resolves_the_repository_and_does_not_write() {
	let ids = Ids::new();
	let server = mount_self_hosted(&ids, setup::uuid(7), None).await;

	let address = setup::self_hosted().to_string();
	let host = setup::self_hosted().registry();
	let workspace = format!("/api/workspace/{}", ids.workspace);

	apply(
		setup::state(ids.workspace),
		&config_with_image(&format!("{host}/{}/my-app:1.27", ids.workspace)),
		&[
			"--dry-run",
			"--server",
			&address,
			"--token",
			"patrv1.given-token",
			"--workspace",
			&ids.workspace.to_string(),
		],
	)
	.await
	.expect("dry run failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET {workspace}/container-registry"),
			format!("GET {workspace}/runner"),
			format!("GET {workspace}/deployment"),
			format!("GET {workspace}/deployment/machine-type"),
		]
	);

	setup::assert_no_writes(server).await;
}

/// On Patr Cloud only `registry.patr.cloud` is the Patr registry, so an image
/// on the host of a self-hosted instance is an external one like any other.
#[tokio::test]
async fn patr_cloud_keeps_another_host_external() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let host = setup::self_hosted().registry();

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_machine_types(
		server,
		ids.workspace,
		ids.other_machine_type,
		ids.machine_type,
	)
	.await;
	mount_deployment_list(server, ids.workspace, vec![]).await;
	mount_repository_list(server, ids.workspace, setup::uuid(7), "my-app").await;
	mount_deployment_create(server, ids.workspace, ids.deployment).await;

	apply(
		setup::state(ids.workspace),
		&config_with_image(&format!("{host}/{}/my-app:1.27", ids.workspace)),
		&[],
	)
	.await
	.expect("apply failed");

	let body = setup::sole_body::<CreateDeploymentRequest>(
		server,
		"POST",
		&format!("/workspace/{}/deployment", ids.workspace),
	)
	.await;

	assert_eq!(
		body.registry,
		DeploymentRegistry::External {
			registry: host,
			image_name: format!("{}/my-app", ids.workspace),
		}
	);
	assert_eq!(body.image_tag, "1.27");
}

/// With no matching deployment, apply creates one and asks for it to be
/// deployed straight away.
#[tokio::test]
async fn create_when_no_deployment_matches() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_machine_types(
		server,
		ids.workspace,
		ids.other_machine_type,
		ids.machine_type,
	)
	.await;
	mount_deployment_list(server, ids.workspace, vec![]).await;
	mount_deployment_create(server, ids.workspace, ids.deployment).await;

	apply(setup::state(ids.workspace), CONFIG, &[])
		.await
		.expect("apply failed");

	let body = setup::sole_body::<CreateDeploymentRequest>(
		server,
		"POST",
		&format!("/workspace/{}/deployment", ids.workspace),
	)
	.await;

	assert_eq!(body.name, "test-deployment");
	assert!(body.deploy_on_create);
	assert_eq!(
		body.registry,
		DeploymentRegistry::External {
			registry: "docker.io".to_string(),
			image_name: "library/nginx".to_string(),
		}
	);
	// Nothing declares a machine type, so a new deployment lands on the first
	// one the workspace lists.
	assert_eq!(body.machine_type, ids.other_machine_type);
	assert!(body.running_details.volumes.is_empty());
}

/// A dry run validates the file and resolves every reference, but must not
/// write anything.
#[tokio::test]
async fn dry_run_does_not_write() {
	let ids = Ids::new();
	let server = mount_existing(&ids).await;

	apply(setup::state(ids.workspace), CONFIG, &["--dry-run"])
		.await
		.expect("dry run failed");

	setup::assert_no_writes(server).await;
}

/// A dry run against a file naming a runner that doesn't exist still fails —
/// validation is the point of the flag.
#[tokio::test]
async fn dry_run_still_reports_unresolvable_references() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, ids.workspace, ids.runner).await;
	mount_deployment_list(server, ids.workspace, vec![]).await;

	let config = CONFIG.replace("test-runner", "runner-that-does-not-exist");
	let error = apply(setup::state(ids.workspace), &config, &["--dry-run"])
		.await
		.expect_err("dry run should have failed on the missing runner");

	assert!(
		error.to_string().contains("runner-that-does-not-exist"),
		"the error should name the missing runner, got: {error}"
	);
}
