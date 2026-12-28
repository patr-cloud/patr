//! `patr deployment info`.

use std::collections::BTreeMap;

use models::api::workspace::secret::*;
use time::OffsetDateTime;

use super::{list::mount_self_hosted_deployment, *};
use crate::apply::mount_repository_info;

/// A secret a variable of the deployment comes from.
const SECRET_NAME: &str = "db-password";

/// Run `patr deployment info` on [`DEPLOYMENT_NAME`], which is `deployment`
/// running as `running_details`. `mount` mounts what else it reads.
async fn info(
	deployment: Deployment,
	running_details: DeploymentRunningDetails,
	mount: impl AsyncFnOnce(&'static MockServer, &Ids),
) -> Output<serde_json::Value> {
	let ids = Ids::new();
	let server = setup::reset().await;
	let deployment = WithId::new(ids.deployment, deployment);

	mount_deployment_list(server, ids.workspace, vec![deployment.clone()]).await;
	mount_deployment_info(server, ids.workspace, deployment, running_details).await;
	mount(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&["deployment", "info", DEPLOYMENT_NAME],
	)
	.await
	.expect("deployment info failed")
}

/// Mount `GET /workspace/{id}/runner/{runner_id}`.
async fn mount_runner(server: &MockServer, ids: &Ids, response: ResponseTemplate) {
	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/runner/{}",
			ids.workspace, ids.runner
		)))
		.respond_with(response)
		.mount(server)
		.await;
}

/// The row of the table in `text` that starts with `label`, and the rows
/// under it that carry on its cell.
fn cell(text: &str, label: &str) -> String {
	text.lines()
		.skip_while(|line| !line.starts_with(&format!("| {label} ")))
		.take_while(|line| !line.starts_with("|-") && !line.starts_with("+-"))
		.collect::<Vec<_>>()
		.join("\n")
}

/// An image on Docker Hub is shown without its registry, as it is pulled.
#[tokio::test]
async fn prints_the_deployment_with_its_runner_and_what_it_runs() {
	let ids = Ids::new();
	let output = info(
		external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "1.27"),
		DeploymentRunningDetails {
			liveness_probe: Some(DeploymentProbe {
				port: 8080,
				path: "/health".to_string(),
			}),
			..running_details_with_volume()
		},
		async |server, ids| mount_runner(server, ids, runner_info(true)).await,
	)
	.await;

	for (label, shown) in [
		("ID", ids.deployment.to_string()),
		("Name", DEPLOYMENT_NAME.to_string()),
		("Status", "✅ Running".to_string()),
		("Image", "library/nginx:1.27".to_string()),
		("Runner", RUNNER_NAME.to_string()),
		("Scale", "1 to 3".to_string()),
		("Ports", "8080 (http)".to_string()),
		("Liveness Probe", "port 8080, path /health".to_string()),
		("Volumes", "/data".to_string()),
	] {
		assert!(
			cell(&output.text, label).contains(&shown),
			"`{label}` doesn't show `{shown}` in:\n{}",
			output.text
		);
	}
	for absent in ["Startup Probe", "Environment Variables", "Config Mounts"] {
		assert!(!output.text.contains(absent), "{}", output.text);
	}
	assert_eq!(output.json["name"], DEPLOYMENT_NAME);
	assert_eq!(output.json["registryType"], "external");
	assert_eq!(output.json["registry"], "docker.io");
	assert_eq!(output.json["imageName"], "library/nginx");
}

/// An image in the Patr registry is shown by its path there, which holds the
/// workspace's ID, and is its repository's ID under `-o json`, with no
/// registry. A variable's value is shown without what could drive the
/// terminal, and one that comes from a secret names the secret and never
/// holds a value.
#[tokio::test]
async fn names_the_repository_and_the_secret_of_a_variable() {
	let (repository_id, secret_id) = (setup::uuid(0x10), setup::uuid(0x11));
	let ids = Ids::new();

	let output = info(
		Deployment {
			registry: DeploymentRegistry::Internal { repository_id },
			..external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "v2")
		},
		DeploymentRunningDetails {
			environment_variables: BTreeMap::from([
				(
					"MODE".to_string(),
					EnvironmentVariableValue::String("\u{1b}[31mprod".to_string()),
				),
				(
					"TOKEN".to_string(),
					EnvironmentVariableValue::Secret {
						from_secret: secret_id,
					},
				),
			]),
			..running_details_with_volume()
		},
		async move |server, ids| {
			mount_runner(server, ids, runner_info(true)).await;
			mount_repository_info(server, ids.workspace, repository_id, "backend").await;
			Mock::given(method("GET"))
				.and(path(format!(
					"/workspace/{}/secret/{secret_id}",
					ids.workspace
				)))
				.respond_with(setup::success(GetSecretInfoResponse {
					secret: WithId::new(
						secret_id,
						Secret {
							name: SECRET_NAME.to_string(),
							created: OffsetDateTime::UNIX_EPOCH,
							last_updated: OffsetDateTime::UNIX_EPOCH,
						},
					),
				}))
				.mount(server)
				.await;
		},
	)
	.await;

	assert!(
		cell(&output.text, "Image")
			.contains(&format!("registry.patr.cloud/{}/backend:v2", ids.workspace)),
		"{}",
		output.text
	);
	assert_eq!(output.json["registryType"], "internal");
	assert_eq!(output.json["repositoryId"], repository_id.to_string());
	assert!(
		output.json.get("registry").is_none() && output.json.get("imageName").is_none(),
		"{}",
		output.json
	);

	let variables = cell(&output.text, "Environment Variables");

	assert!(variables.contains("MODE=prod"), "{variables}");
	assert!(
		variables.contains(&format!("TOKEN (from secret `{SECRET_NAME}`)")),
		"{variables}"
	);
	assert!(!output.text.contains('\u{1b}'), "{:?}", output.text);
}

/// Someone who can view the deployment but not its runner, its repository or
/// the secret of a variable sees each by its ID.
#[tokio::test]
async fn shows_ids_for_what_it_cannot_view() {
	let (repository_id, secret_id) = (setup::uuid(0x10), setup::uuid(0x11));
	let ids = Ids::new();

	let output = info(
		Deployment {
			registry: DeploymentRegistry::Internal { repository_id },
			..external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "v2")
		},
		DeploymentRunningDetails {
			environment_variables: BTreeMap::from([(
				"TOKEN".to_string(),
				EnvironmentVariableValue::Secret {
					from_secret: secret_id,
				},
			)]),
			..running_details_with_volume()
		},
		async move |server, ids| {
			mount_runner(server, ids, setup::error(ErrorType::Unauthorized)).await;
			for route in [
				format!(
					"/workspace/{}/container-registry/{repository_id}",
					ids.workspace
				),
				format!("/workspace/{}/secret/{secret_id}", ids.workspace),
			] {
				Mock::given(method("GET"))
					.and(path(route))
					.respond_with(setup::error(ErrorType::ResourceDoesNotExist))
					.mount(server)
					.await;
			}
		},
	)
	.await;

	for (label, shown) in [
		("Runner", format!("ID `{}`", ids.runner)),
		(
			"Image",
			format!("registry.patr.cloud/{}/{repository_id}:v2", ids.workspace),
		),
		(
			"Environment Variables",
			format!("TOKEN (from secret ID `{secret_id}`)"),
		),
	] {
		assert!(
			cell(&output.text, label).contains(&shown),
			"`{label}` doesn't show `{shown}` in:\n{}",
			output.text
		);
	}
}

/// On a self-hosted server, an image in the Patr registry is on the server's
/// own address.
#[tokio::test]
async fn shows_an_image_on_the_registry_of_a_self_hosted_server() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let image =
		mount_self_hosted_deployment(server, ids.workspace, ids.runner, ids.machine_type).await;

	let output = setup::run(
		setup::self_hosted_state(ids.workspace),
		&["deployment", "info", &list::deployment_id(0).to_string()],
	)
	.await
	.expect("deployment info failed");

	assert!(
		cell(&output.text, "Image").contains(&image),
		"{}",
		output.text
	);
}
