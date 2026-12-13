use std::{
	collections::{BTreeSet, HashMap},
	time::Duration,
};

use ::time::OffsetDateTime;
use bollard::{
	Docker,
	errors::Error as DockerError,
	models::{EventMessageTypeEnum, SwarmInitRequest, SwarmSpec},
	query_parameters::{
		EventsOptions,
		ListConfigsOptions,
		ListServicesOptions,
		ListVolumesOptions,
	},
};
use common::runner::controller::spec_hash;
use futures::{Stream, StreamExt, stream};
use models::api::workspace::{deployment::*, runner::*};

use crate::prelude::*;

/// A Patr runner that uses Docker to run deployments.
#[derive(Debug, Clone)]
pub struct DockerRunner {
	/// The [`Docker`] client (cheaply clonable; internally an `Arc`).
	pub docker: Docker,
	/// The runner settings.
	pub settings: RunnerSettings<DockerSettings>,
}

impl RunnerExecutor for DockerRunner {
	type Settings = DockerSettings;

	fn runner_exposure_type(settings: &RunnerSettings<Self::Settings>) -> RunnerExposureType {
		settings.data.runner_exposure_type.clone()
	}

	async fn initialize(settings: &RunnerSettings<Self::Settings>) -> Result<Self, RunnerError> {
		// Honors the DOCKER_HOST env var, falling back to the platform-default
		// local socket when unset.
		let docker = Docker::connect_with_defaults()
			.map_err(RunnerError::host)?
			.negotiate_version()
			.await
			.map_err(RunnerError::host)?;

		let swarm = docker.inspect_swarm().await.ok();

		if swarm.and_then(|swarm| swarm.id).is_none() {
			docker
				.init_swarm({
					SwarmInitRequest {
						listen_addr: Some(settings.data.docker_swarm_listen_addr.clone()),
						spec: Some(SwarmSpec {
							labels: Some([("managed-by".to_string(), "patr".to_string())].into()),
							..Default::default()
						}),
						..Default::default()
					}
				})
				.await
				.map_err(RunnerError::host)?;
		}

		Ok(Self {
			docker,
			settings: settings.clone(),
		})
	}

	async fn upsert_deployment(
		&self,
		deployment: WithId<Deployment>,
		running_details: DeploymentRunningDetails,
		spec_hash: &str,
	) -> Result<ReconcileOutcome, RunnerError> {
		deployment::upsert(self, deployment, running_details, spec_hash).await
	}

	async fn list(&self) -> Result<BTreeSet<Key>, RunnerError> {
		let filters = HashMap::from([(
			String::from("label"),
			vec![String::from("managed-by=patr"), String::from("patr.owner")],
		)]);

		let services = self
			.docker
			.list_services(Some(ListServicesOptions {
				filters: Some(filters.clone()),
				status: None,
			}))
			.await
			.map_err(RunnerError::host)?;
		let configs = self
			.docker
			.list_configs(Some(ListConfigsOptions {
				filters: Some(filters.clone()),
			}))
			.await
			.map_err(RunnerError::host)?;
		let volumes = self
			.docker
			.list_volumes(Some(ListVolumesOptions {
				filters: Some(filters),
			}))
			.await
			.map_err(RunnerError::host)?
			.volumes
			.unwrap_or_default();

		// An owner that doesn't parse isn't ours to touch.
		Ok(services
			.into_iter()
			.filter_map(|service| service.spec?.labels)
			.chain(configs.into_iter().filter_map(|config| config.spec?.labels))
			.chain(volumes.into_iter().map(|volume| volume.labels))
			.filter_map(|labels| labels.get("patr.owner")?.parse().ok())
			.collect())
	}

	async fn delete_deployment(&self, id: Uuid) -> Result<ReconcileOutcome, RunnerError> {
		deployment::delete(self, id).await
	}

	async fn reconcile_system(&self, routes: &[Route]) -> Result<ReconcileOutcome, RunnerError> {
		// What the runner's own services are built from, besides the configs
		// they mount.
		let hash = spec_hash(&(
			&self.settings.data,
			common::prelude::constants::SPEC_VERSION,
		))?;

		let ingress_configs = ingress::reconcile(self, routes, &hash).await?;
		let alloy_config = alloy::reconcile(&self.docker, &self.settings, &hash).await?;

		// Clean up excess config mounts:
		// The services now use exactly these configs, so any other config of
		// the runner's own is left over: an earlier Caddyfile, or a page or
		// Alloy config that has since changed.
		let expected_configs = ingress_configs
			.into_iter()
			.chain([alloy_config])
			.collect::<BTreeSet<_>>();
		let existing_configs = self
			.docker
			.list_configs(Some(ListConfigsOptions {
				filters: Some(HashMap::from([(
					String::from("label"),
					crate::utils::object_labels(Key::System)
						.into_iter()
						.map(|(key, value)| format!("{key}={value}"))
						.collect(),
				)])),
			}))
			.await
			.map_err(RunnerError::host)?
			.into_iter()
			.filter_map(|config| config.spec?.name)
			.collect::<BTreeSet<_>>();
		for name in existing_configs.difference(&expected_configs) {
			match self.docker.delete_config(name).await {
				Ok(()) |
				Err(DockerError::DockerResponseServerError {
					status_code: 404, ..
				}) => {}
				// Still in use by a task that hasn't gone yet
				Err(DockerError::DockerResponseServerError {
					status_code: 400 | 409,
					..
				}) => return Ok(ReconcileOutcome::RequeueAfter(Duration::from_secs(2))),
				Err(err) => return Err(RunnerError::host(err)),
			}
		}

		Ok(ReconcileOutcome::Done)
	}

	async fn update_ingress_token(&self, token: String) -> Result<bool, RunnerError> {
		ingress::update_ingress_tunnel_token(&self.docker, token).await
	}

	async fn observe_deployment(
		&self,
		deployment_id: Uuid,
	) -> Result<Option<ObservedDeployment>, RunnerError> {
		deployment::observe(self, deployment_id).await
	}

	fn watch(&self) -> impl Stream<Item = Key> + Send + use<> {
		// The events that change what `observe` reports, or a service. Health
		// checks run as execs, so with `exec_*` events every health check would
		// reconcile its deployment.
		let options = |since: i64| EventsOptions {
			since: Some(since.to_string()),
			until: None,
			filters: Some(HashMap::from([
				(
					String::from("type"),
					vec![String::from("container"), String::from("service")],
				),
				(
					String::from("event"),
					[
						"start",
						"die",
						"oom",
						"health_status",
						"create",
						"update",
						"remove",
					]
					.map(String::from)
					.to_vec(),
				),
			])),
		};
		let since = OffsetDateTime::now_utc().unix_timestamp();

		stream::unfold(
			(
				self.docker.clone(),
				Box::pin(self.docker.events(Some(options(since)))),
				since,
				0u32,
			),
			move |(docker, mut events, mut since, mut failures)| async move {
				loop {
					let event = match events.next().await {
						Some(Ok(event)) => event,
						// `None` if Docker ended the stream
						error => {
							// The event stream should never fail. After enough
							// failures in a row it ends, and the runner with it.
							failures += 1;
							if failures >= constants::MAX_WATCH_FAILURES {
								error!(?error, "Docker's event stream keeps failing");
								return None;
							}
							let delay = Duration::from_secs(1) * 2u32.pow(failures);
							warn!(
								?error,
								?delay,
								"Docker's event stream stopped, reconnecting"
							);
							tokio::time::sleep(delay).await;
							// Docker replays the events since the last one seen
							events = Box::pin(docker.events(Some(options(since))));
							continue;
						}
					};
					failures = 0;
					since = event.time.unwrap_or(since);

					let Some(attributes) = event.actor.and_then(|actor| actor.attributes) else {
						continue;
					};
					// Docker's events carry the service's name, not its labels.
					let service = match event.typ {
						Some(EventMessageTypeEnum::CONTAINER) => {
							attributes.get("com.docker.swarm.service.name")
						}
						Some(EventMessageTypeEnum::SERVICE) => attributes.get("name"),
						_ => None,
					};
					let key = service.and_then(|name| {
						if let Some(id) = name.strip_prefix("patr-") &&
							let Ok(id) = id.parse()
						{
							return Some(Key::Deployment(id));
						}
						[
							constants::INGRESS_SERVICE_NAME,
							constants::TUNNEL_SERVICE_NAME,
							constants::ALLOY_SERVICE_NAME,
						]
						.contains(&name.as_str())
						.then_some(Key::System)
					});
					if let Some(key) = key {
						return Some((key, (docker, events, since, failures)));
					}
				}
			},
		)
	}
}
