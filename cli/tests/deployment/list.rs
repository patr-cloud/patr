//! `patr deployments`.

use cli::prelude::*;
use models::api::workspace::{container_registry::*, deployment::*, runner::*};
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path, query_param},
};

use crate::{
	apply::{
		RUNNER_NAME,
		external_deployment,
		mount_deployment_list,
		mount_repository_info,
		repository,
		running_details_with_volume,
	},
	setup,
};

/// Every deployment status, with the label the deployment tables show for it.
pub const STATUS_LABELS: [(DeploymentStatus, &str); 11] = [
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
		"✅ Running",
	),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
		"🟡 Deploying",
	),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped),
		"🟧 Stopped",
	),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Errored),
		"❌ Errored",
	),
	(DeploymentStatus::Unreachable, "❓ Runner offline"),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Crashing),
		"💥 Crashing",
	),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::HealthCheckFailing),
		"🩺 Health check failing",
	),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::ImagePullFailed),
		"📦 Image pull failed",
	),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::InvalidArchitecture),
		"🧩 Invalid architecture",
	),
	(DeploymentStatus::Stopping, "🟠 Stopping"),
	(
		DeploymentStatus::Observed(ObservedDeploymentStatus::Unknown),
		"❔ Unknown",
	),
];

struct Ids {
	workspace: Uuid,
	runner: Uuid,
	machine_type: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: Uuid::parse_str("00000000000000000000000000000001").unwrap(),
			runner: Uuid::parse_str("00000000000000000000000000000002").unwrap(),
			machine_type: Uuid::parse_str("00000000000000000000000000000003").unwrap(),
		}
	}
}

/// The ID of the deployment in [`STATUS_LABELS`] position `index`.
pub fn deployment_id(index: usize) -> Uuid {
	Uuid::parse_str(&format!("{:032x}", 0x100 + index)).unwrap()
}

/// Mount `GET /workspace/{id}/deployment` returning one deployment on
/// `runner_id` per [`STATUS_LABELS`] entry, and `GET
/// /workspace/{id}/runner/{runner_id}` for the runner name each row shows.
pub async fn mount_deployment_per_status(
	server: &MockServer,
	workspace_id: Uuid,
	runner_id: Uuid,
	machine_type: Uuid,
) {
	mount_deployment_list(
		server,
		workspace_id,
		STATUS_LABELS
			.iter()
			.enumerate()
			.map(|(index, (status, _))| {
				WithId::new(
					deployment_id(index),
					Deployment {
						status: *status,
						..external_deployment(
							&format!("deployment-{index}"),
							runner_id,
							machine_type,
							"1.27",
						)
					},
				)
			})
			.collect(),
	)
	.await;

	mount_runner_info(server, workspace_id, runner_id).await;
}

/// Mount `GET /workspace/{id}/runner/{runner_id}`, for the runner name each
/// row of a deployment table shows.
pub async fn mount_runner_info(server: &MockServer, workspace_id: Uuid, runner_id: Uuid) {
	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{workspace_id}/runner/{runner_id}"
		)))
		.respond_with(setup::success(GetRunnerInfoResponse {
			runner: WithId::new(
				runner_id,
				Runner {
					name: RUNNER_NAME.to_string(),
					connected: true,
					last_seen: None,
					version: "0.1.0".parse().expect("valid semver"),
				},
			),
		}))
		.mount(server)
		.await;
}

/// Mount `GET /workspace/{id}/deployment` as `total` deployments on
/// `runner_id` that are served a page at a time.
pub async fn mount_deployment_pages(
	server: &MockServer,
	workspace_id: Uuid,
	runner_id: Uuid,
	machine_type: Uuid,
	total: usize,
) {
	setup::mount_pages(
		server,
		&format!("/workspace/{workspace_id}/deployment"),
		total,
		move |page| ListDeploymentResponse {
			deployments: page
				.map(|index| {
					WithId::new(
						deployment_id(index),
						external_deployment(
							&format!("deployment-{index}"),
							runner_id,
							machine_type,
							"1.27",
						),
					)
				})
				.collect(),
		},
	)
	.await;
}

/// The repository the deployment in the Patr registry runs an image of.
const REPOSITORY_NAME: &str = "backend";
/// The ID of [`REPOSITORY_NAME`].
const REPOSITORY_ID: &str = "00000000000000000000000000000200";

/// Mount `GET /workspace/{id}/deployment` returning three deployments on
/// `runner_id`, in this order: one that runs an image in the Patr registry,
/// one on Docker Hub and one in another registry. With them, what a row shows
/// of each: the runner's name, and the name of the repository.
pub async fn mount_deployment_per_registry(
	server: &MockServer,
	workspace_id: Uuid,
	runner_id: Uuid,
	machine_type: Uuid,
) {
	let repository_id = Uuid::parse_str(REPOSITORY_ID).unwrap();

	mount_deployment_list(
		server,
		workspace_id,
		vec![
			WithId::new(
				deployment_id(0),
				Deployment {
					registry: DeploymentRegistry::Internal { repository_id },
					..external_deployment("in-the-patr-registry", runner_id, machine_type, "v2")
				},
			),
			WithId::new(
				deployment_id(1),
				external_deployment("on-docker-hub", runner_id, machine_type, "1.27"),
			),
			WithId::new(
				deployment_id(2),
				Deployment {
					registry: DeploymentRegistry::External {
						registry: "ghcr.io".to_string(),
						image_name: "org/app".to_string(),
					},
					..external_deployment("in-another-registry", runner_id, machine_type, "v3")
				},
			),
		],
	)
	.await;

	mount_repository_info(server, workspace_id, repository_id, REPOSITORY_NAME).await;
	mount_runner_info(server, workspace_id, runner_id).await;
}

/// Assert `output` has the image of every [`mount_deployment_per_registry`]
/// deployment: in its row as it is pulled, which for the Patr registry is its
/// path there, and under `-o json` as the API gave it.
pub fn assert_images(output: &Output<serde_json::Value>, workspace_id: Uuid) {
	for (index, image) in [
		format!("registry.patr.cloud/{workspace_id}/{REPOSITORY_NAME}:v2"),
		"library/nginx:1.27".to_string(),
		"ghcr.io/org/app:v3".to_string(),
	]
	.into_iter()
	.enumerate()
	{
		let id = deployment_id(index).to_string();
		let row = output
			.text
			.lines()
			.find(|line| line.contains(&id))
			.unwrap_or_else(|| panic!("no row for the deployment {id} in:\n{}", output.text));

		assert!(
			row.split('|').any(|cell| cell.trim() == image),
			"the row should show `{image}`, got: {row}"
		);
	}

	let deployments = &output.json["deployments"];

	assert_eq!(deployments[0]["registryType"], "internal");
	assert_eq!(deployments[0]["repositoryId"], REPOSITORY_ID);
	assert!(
		deployments[0].get("registry").is_none() && deployments[0].get("imageName").is_none(),
		"{}",
		deployments[0]
	);

	for (index, registry, image_name) in
		[(1, "docker.io", "library/nginx"), (2, "ghcr.io", "org/app")]
	{
		assert_eq!(deployments[index]["registryType"], "external");
		assert_eq!(deployments[index]["registry"], registry);
		assert_eq!(deployments[index]["imageName"], image_name);
		assert!(
			deployments[index].get("repositoryId").is_none(),
			"{}",
			deployments[index]
		);
	}
}

/// Mount, on [`setup::self_hosted`], a deployment on `runner_id` that runs
/// `backend:v2` from the Patr registry: the list it is alone in, the
/// deployment itself, which is [`deployment_id`] `0`, its runner and its
/// repository. It hands back the image as the commands show it, which is on
/// the instance's own registry.
pub async fn mount_self_hosted_deployment(
	server: &MockServer,
	workspace_id: Uuid,
	runner_id: Uuid,
	machine_type: Uuid,
) -> String {
	let repository_id = setup::uuid(0x200);
	let route = format!("/workspace/{workspace_id}");
	let deployment = WithId::new(
		deployment_id(0),
		Deployment {
			registry: DeploymentRegistry::Internal { repository_id },
			..external_deployment("backend", runner_id, machine_type, "v2")
		},
	);
	let listed = deployment.clone();

	setup::mount_pages(server, &format!("/api{route}/deployment"), 1, move |page| {
		ListDeploymentResponse {
			deployments: page.map(|_| listed.clone()).collect(),
		}
	})
	.await;
	setup::mount_self_hosted(
		server,
		&format!("{route}/deployment/{}", deployment.id),
		GetDeploymentInfoResponse {
			deployment,
			running_details: running_details_with_volume(),
		},
	)
	.await;
	setup::mount_self_hosted(
		server,
		&format!("{route}/runner/{runner_id}"),
		GetRunnerInfoResponse {
			runner: WithId::new(
				runner_id,
				Runner {
					name: RUNNER_NAME.to_string(),
					connected: true,
					last_seen: None,
					version: "0.1.0".parse().expect("valid semver"),
				},
			),
		},
	)
	.await;
	setup::mount_self_hosted(
		server,
		&format!("{route}/container-registry/{repository_id}"),
		GetContainerRepositoryInfoResponse {
			repository: repository("backend"),
		},
	)
	.await;

	format!(
		"{}/{workspace_id}/backend:v2",
		setup::self_hosted().registry()
	)
}

/// Assert every [`STATUS_LABELS`] deployment's row in `text` shows its label.
pub fn assert_status_labels(text: &str) {
	for (index, (status, label)) in STATUS_LABELS.iter().enumerate() {
		let id = deployment_id(index).to_string();
		let row = text
			.lines()
			.find(|line| line.contains(&id))
			.unwrap_or_else(|| panic!("no row for the {status} deployment in:\n{text}"));

		assert!(
			row.contains(label),
			"the {status} deployment should show `{label}`, got: {row}"
		);
	}
}

#[tokio::test]
async fn shows_a_label_for_every_status() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_deployment_per_status(server, ids.workspace, ids.runner, ids.machine_type).await;

	let output = setup::run(setup::state(ids.workspace), &["deployments"])
		.await
		.expect("listing deployments failed");

	assert_status_labels(&output.text);
}

#[tokio::test]
async fn shows_the_image_of_each_kind_of_registry() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_deployment_per_registry(server, ids.workspace, ids.runner, ids.machine_type).await;

	let output = setup::run(setup::state(ids.workspace), &["deployments"])
		.await
		.expect("listing deployments failed");

	assert_images(&output, ids.workspace);
}

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_deployment_pages(server, ids.workspace, ids.runner, ids.machine_type, 45).await;
	mount_runner_info(server, ids.workspace, ids.runner).await;

	let output = setup::run(setup::state(ids.workspace), &["deployments"])
		.await
		.expect("listing deployments failed");

	assert_eq!(
		setup::pages_read(server, &format!("/workspace/{}/deployment", ids.workspace)).await,
		["0", "1", "2"]
	);
	assert_eq!(
		output.json["deployments"].as_array().map(Vec::len),
		Some(45)
	);
	assert!(output.text.contains("deployment-44"), "{}", output.text);
}

/// A list that says it has more than it hands back ends at the page that
/// comes back empty.
#[tokio::test]
async fn stops_at_an_empty_page() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/deployment", ids.workspace);

	Mock::given(method("GET"))
		.and(path(route.as_str()))
		.and(query_param("page", "0"))
		.respond_with(setup::success_list(
			ListDeploymentResponse {
				deployments: (0..20)
					.map(|index| {
						WithId::new(
							deployment_id(index),
							external_deployment(
								&format!("deployment-{index}"),
								ids.runner,
								ids.machine_type,
								"1.27",
							),
						)
					})
					.collect(),
			},
			21,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(route.as_str()))
		.and(query_param("page", "1"))
		.respond_with(setup::success_list(
			ListDeploymentResponse {
				deployments: vec![],
			},
			21,
		))
		.mount(server)
		.await;
	mount_runner_info(server, ids.workspace, ids.runner).await;

	let output = setup::run(setup::state(ids.workspace), &["deployments"])
		.await
		.expect("listing deployments failed");

	assert_eq!(setup::pages_read(server, &route).await, ["0", "1"]);
	assert_eq!(
		output.json["deployments"].as_array().map(Vec::len),
		Some(20)
	);
}

/// On a self-hosted server, an image in the Patr registry is on the server's
/// own address.
#[tokio::test]
async fn shows_an_image_on_the_registry_of_a_self_hosted_server() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let image =
		mount_self_hosted_deployment(server, ids.workspace, ids.runner, ids.machine_type).await;

	let output = setup::run(setup::self_hosted_state(ids.workspace), &["deployments"])
		.await
		.expect("listing deployments failed");

	assert!(output.text.contains(&image), "{}", output.text);
	assert!(
		!output.text.contains("registry.patr.cloud"),
		"{}",
		output.text
	);
	assert!(
		setup::routes(server)
			.await
			.iter()
			.all(|route| route.starts_with("GET /api/")),
		"{:?}",
		setup::routes(server).await
	);
}
