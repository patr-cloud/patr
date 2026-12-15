use std::{
	collections::{BTreeSet, HashMap},
	time::Duration,
};

use ::time::OffsetDateTime;
use bollard::{
	auth::DockerCredentials,
	errors::Error as DockerError,
	models::{
		HealthConfig,
		Mount,
		MountType,
		MountVolumeOptions,
		NetworkAttachmentConfig,
		Platform,
		ServiceSpec,
		ServiceSpecMode,
		ServiceSpecModeReplicated,
		ServiceSpecUpdateConfig,
		ServiceSpecUpdateConfigOrderEnum,
		ServiceUpdateStatusStateEnum,
		TaskSpec,
		TaskSpecContainerSpec,
		TaskSpecContainerSpecConfigs,
		TaskSpecContainerSpecFile1,
		TaskSpecPlacement,
		TaskState,
		VolumeCreateRequest,
	},
	query_parameters::{
		ListConfigsOptions,
		ListContainersOptions,
		ListServicesOptions,
		ListTasksOptions,
		ListVolumesOptions,
		RemoveVolumeOptions,
	},
};
use futures::{StreamExt, TryStreamExt, future};
use models::{
	api::workspace::{container_registry::*, deployment::*},
	utils::constants::CONTAINER_REGISTRY_URL,
};

use crate::prelude::*;

/// Upsert (create or update) a deployment. This will create the service if
/// it does not exist, or update the service if it does exist.
pub(crate) async fn upsert(
	DockerRunner {
		docker, settings, ..
	}: &DockerRunner,
	WithId {
		id,
		data:
			Deployment {
				name: _,
				registry,
				image_tag,
				status: _, // TODO handle paused deployments
				should_run,
				machine_type: _, // TODO
				runner: _,
				current_live_digest,
			},
	}: WithId<Deployment>,
	DeploymentRunningDetails {
		deploy_on_push: _,
		min_horizontal_scale,
		max_horizontal_scale: _,
		ports: _,
		environment_variables,
		startup_probe,
		liveness_probe,
		config_mounts,
		volumes,
	}: DeploymentRunningDetails,
	spec_hash: &str,
) -> Result<ReconcileOutcome, RunnerError> {
	let service_name = format!("patr-{}", id);

	// Resolve the image path. PatrRegistry deployments only carry a
	// `repository_id` locally — look up the repo name via the API to build the
	// `{workspace_id}/{repo_name}` path the registry expects.
	let image_path = match &registry {
		DeploymentRegistry::PatrRegistry { repository_id, .. } => {
			let RunnerSettings {
				workspace_id,
				api_token,
				user_agent,
				..
			} = settings;
			let repository = client::make_request(
				ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
					.path(GetContainerRepositoryInfoPath {
						workspace_id: *workspace_id,
						repository_id: *repository_id,
					})
					.headers(GetContainerRepositoryInfoRequestHeaders {
						authorization: api_token.clone(),
						user_agent: user_agent.clone(),
					})
					.query(())
					.body(GetContainerRepositoryInfoRequest)
					.build(),
			)
			.await
			.map_err(|err| err.body.error)?
			.body
			.repository;
			format!(
				"{}/{}/{}",
				registry.registry_url(),
				workspace_id,
				repository.name
			)
		}
		DeploymentRegistry::ExternalRegistry {
			registry: reg,
			image_name,
		} => format!("{}/{}", reg, image_name),
	};

	let image = if let Some(digest) = &current_live_digest {
		format!("{}@{}", image_path, digest)
	} else {
		format!("{}:{}", image_path, image_tag)
	};

	// Build registry credentials for both image pull and Swarm task scheduling.
	// Patr registry images need managed-mode auth; external registries are
	// pulled anonymously here.
	let registry_auth = if registry.is_patr_registry() {
		Some(DockerCredentials {
			username: Some("patr".to_string()),
			password: Some(settings.api_token.0.token().to_string()),
			serveraddress: Some(registry.registry_url()),
			..Default::default()
		})
	} else {
		None
	};

	// Tell Swarm which platforms the image has, as the `docker` CLI does, so one
	// that can't run here is never scheduled. A lookup that fails leaves them
	// out, and Swarm reports whatever happens.
	let platforms = if should_run {
		tokio::time::timeout(
			constants::REGISTRY_LOOKUP_TIMEOUT,
			docker.inspect_registry_image(&image, registry_auth.clone()),
		)
		.await
		.map_err(RunnerError::host)
		.and_then(|image| image.map_err(RunnerError::host))
		.inspect_err(|err| warn!(%err, "Failed to look up the image's platforms"))
		.ok()
		.map(|image| {
			image
				.platforms
				.into_iter()
				.map(|platform| Platform {
					architecture: platform.architecture,
					os: platform.os,
				})
				.collect::<Vec<_>>()
		})
	} else {
		None
	};

	// Build health check from probes. Docker Swarm only supports a single
	// healthcheck, so we prefer liveness_probe over startup_probe if both are
	// provided. The health check will be used for container health monitoring.
	let health_check = liveness_probe
		.as_ref()
		.or(startup_probe.as_ref())
		.map(|probe| HealthConfig {
			test: Some(vec![
				String::from("CMD-SHELL"),
				format!(
					"curl -sf http://localhost:{}{} || exit 1",
					probe.port, probe.path
				),
			]),
			// Default interval of 30 seconds
			interval: Some(30_000_000_000), // 30s in nanoseconds
			// Default timeout of 10 seconds
			timeout: Some(10_000_000_000), // 10s in nanoseconds
			// 3 retries before marking unhealthy
			retries: Some(3),
			// Start period - give container time to start before health checks begin
			// Use startup_probe interval if available, otherwise default to 60s
			start_period: if startup_probe.is_some() {
				Some(60_000_000_000) // 60s in nanoseconds
			} else {
				Some(10_000_000_000) // 10s in nanoseconds
			},
			..Default::default()
		});

	let host_ip = docker
		.inspect_network("bridge", None)
		.await
		.ok()
		.and_then(|network| network.ipam)
		.and_then(|ipam| ipam.config)
		.and_then(|configs| configs.into_iter().next())
		.and_then(|config| config.gateway)
		.unwrap_or_else(|| String::from("172.17.0.1"));

	// Materialize config mounts as Docker Swarm configs and attach them to the
	// container spec. Each mount gets its own config with base_name
	// `config-{id}-{N}` where N is the ordinal after sorting the mounts by path
	// — explicit sort keeps the ordinal stable regardless of map type.
	// Per-ordinal base_name means same-content-at-different-paths never
	// clashes on the final Docker config name. The names are remembered: they
	// are the only config mounts this deployment should have.
	let mut sorted_mounts = config_mounts.iter().collect::<Vec<_>>();
	sorted_mounts.sort_by(|(a, _), (b, _)| a.cmp(b));
	let mut mount_configs = Vec::with_capacity(config_mounts.len());
	let mut expected_configs = BTreeSet::new();

	for (ordinal, (path, content)) in sorted_mounts.into_iter().enumerate() {
		let (config_id, config_name) = crate::utils::ensure_config(
			docker,
			&format!("config-{}-{}", id, ordinal),
			crate::utils::object_labels(Key::Deployment(id)),
			content.as_slice(),
		)
		.await?;
		expected_configs.insert(config_name.clone());

		mount_configs.push(TaskSpecContainerSpecConfigs {
			file: Some(TaskSpecContainerSpecFile1 {
				name: Some(path.clone()),
				mode: Some(0o444),
				uid: Some(String::from("0")),
				gid: Some(String::from("0")),
			}),
			config_id: Some(config_id),
			config_name: Some(config_name),
			runtime: None,
		});
	}

	// Volumes: one named Docker volume per path, mounted read-write. The name
	// is derived from the path, so removing a path and re-adding it later
	// finds the same data — detaching never deletes a volume; only
	// `delete()` does.
	//
	// Volumes are created explicitly (rather than by the daemon on first
	// mount) so they carry the labels `delete()` sweeps on. The same labels go
	// on the mount too, for the case where the daemon creates one anyway.
	let volume_labels = crate::utils::object_labels(Key::Deployment(id));
	let mut volume_mounts = Vec::with_capacity(volumes.len());
	for path in volumes.keys() {
		let volume_name = crate::utils::deployment_volume_name(id, path);
		let exists = match docker.inspect_volume(&volume_name).await {
			Ok(_) => true,
			Err(bollard::errors::Error::DockerResponseServerError {
				status_code: 404, ..
			}) => false,
			Err(err) => {
				error!("Error inspecting volume `{}`: {:?}", volume_name, err);
				return Err(RunnerError::host(err));
			}
		};
		if !exists {
			docker
				.create_volume(VolumeCreateRequest {
					name: Some(volume_name.clone()),
					labels: Some(volume_labels.clone()),
					..Default::default()
				})
				.await
				.map_err(|err| {
					error!(
						"Error creating volume `{}` for `{}`: {:?}",
						volume_name, path, err
					);
					RunnerError::host(err)
				})?;
		}

		volume_mounts.push(Mount {
			target: Some(path.clone()),
			source: Some(volume_name),
			typ: Some(MountType::VOLUME),
			read_only: Some(false),
			volume_options: Some(MountVolumeOptions {
				labels: Some(volume_labels.clone()),
				..Default::default()
			}),
			..Default::default()
		});
	}

	// Build the service spec
	let networks = Some(vec![NetworkAttachmentConfig {
		target: Some(String::from(constants::INGRESS_NETWORK_NAME)),
		aliases: Some(vec![format!("{}.onpatr.local", id)]),
		driver_opts: None,
	}]);

	let service_spec = ServiceSpec {
		name: Some(service_name.clone()),
		// Nothing else goes on the service: the spec hash is what says
		// whether it is applied.
		labels: Some({
			let mut labels = crate::utils::object_labels(Key::Deployment(id));
			labels.insert(String::from("patr.specHash"), String::from(spec_hash));
			labels
		}),
		task_template: Some(TaskSpec {
			container_spec: Some(TaskSpecContainerSpec {
				image: Some(image.clone()),
				hostname: Some(format!("{}.onpatr.cloud", id)),
				// A stopped deployment is its service scaled to zero. It carries
				// no env, so stopping never waits on the secrets store.
				env: Some(
					futures::stream::iter(environment_variables)
						.filter(|_| future::ready(should_run))
						.then(|(key, value)| async move {
							let value = match value {
								EnvironmentVariableValue::String(value) => value,
								EnvironmentVariableValue::Secret { from_secret } => {
									let RunnerSettings {
										workspace_id,
										runner_id,
										api_token,
										..
									} = settings;
									secrets::get_secret_value(
										*runner_id,
										api_token,
										*workspace_id,
										from_secret,
									)
									.await?
								}
							};

							Ok::<_, RunnerError>(format!("{}={}", key, value))
						})
						.try_collect::<Vec<_>>()
						.await?,
				),
				// Any other label would restart every task when it changes.
				labels: Some(crate::utils::object_labels(Key::Deployment(id))),
				health_check,
				hosts: Some(vec![format!("{host_ip} host.docker.internal")]),
				mounts: if volume_mounts.is_empty() {
					None
				} else {
					Some(volume_mounts)
				},
				configs: if mount_configs.is_empty() {
					None
				} else {
					Some(mount_configs)
				},
				..Default::default()
			}),
			networks,
			placement: platforms.map(|platforms| TaskSpecPlacement {
				platforms: Some(platforms),
				..Default::default()
			}),
			..Default::default()
		}),
		mode: Some(ServiceSpecMode {
			replicated: Some(ServiceSpecModeReplicated {
				// Use min_horizontal_scale as the initial replica count
				// Autoscaling between min and max would require external tools
				replicas: Some(
					if should_run {
						min_horizontal_scale as i64
					} else {
						0
					},
				),
			}),
			..Default::default()
		}),
		update_config: Some(ServiceSpecUpdateConfig {
			// Zero-downtime deploys for stateless deployments: start the new
			// task, then stop the old one. Traffic reaches the service through
			// the ingress network alias, not a published host port, so both
			// tasks can coexist briefly.
			//
			// A deployment with volumes must be `stop-first`: the old task has
			// to release its volumes before the new one mounts them, or both
			// write the same directory at once.
			order: Some(
				if volumes.is_empty() {
					ServiceSpecUpdateConfigOrderEnum::START_FIRST
				} else {
					ServiceSpecUpdateConfigOrderEnum::STOP_FIRST
				},
			),
			..Default::default()
		}),
		..Default::default()
	};

	crate::utils::upsert_service(docker, service_spec, registry_auth).await?;
	info!("Service applied");

	// Its service now mounts exactly the expected configs, so any other config
	// mount of this deployment is left over from an earlier spec.
	//
	// There is deliberately no volume analogue of this sweep. A volume whose
	// path was removed from the deployment must survive, so re-adding the path
	// gets the data back. Volumes are only reclaimed by `delete()`.
	let existing_configs = docker
		.list_configs(Some(ListConfigsOptions {
			filters: Some(HashMap::from([(
				String::from("label"),
				crate::utils::object_labels(Key::Deployment(id))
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
		match docker.delete_config(name).await {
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

/// Delete the deployment with the given ID: remove its service, its config
/// mounts and its volumes. Irreversible.
pub(crate) async fn delete(
	DockerRunner { docker, .. }: &DockerRunner,
	id: Uuid,
) -> Result<ReconcileOutcome, RunnerError> {
	let owner = HashMap::from([(
		String::from("label"),
		crate::utils::object_labels(Key::Deployment(id))
			.into_iter()
			.map(|(key, value)| format!("{key}={value}"))
			.collect(),
	)]);

	match docker.delete_service(&format!("patr-{}", id)).await {
		Ok(()) |
		Err(DockerError::DockerResponseServerError {
			status_code: 404, ..
		}) => {}
		Err(err) => {
			error!("Error removing service: {:?}", err);
			return Err(RunnerError::host(err));
		}
	}

	// `delete_service` returns before Swarm's task reaper has removed the
	// exited task containers, and a stopped-but-not-yet-removed container
	// still holds its configs and volumes, so the first attempts are refused
	// as in use. Whatever is still held is left for the next pass, rather than
	// passing `force`: `force` doesn't override an in-use volume, it only
	// corrupts the daemon's refcount when it fails.
	let mut held = false;

	let mount_configs = docker
		.list_configs(Some(ListConfigsOptions {
			filters: Some(owner.clone()),
		}))
		.await
		.map_err(RunnerError::host)?;
	for config_id in mount_configs.into_iter().filter_map(|config| config.id) {
		match docker.delete_config(&config_id).await {
			Ok(()) |
			Err(DockerError::DockerResponseServerError {
				status_code: 404, ..
			}) => {}
			Err(DockerError::DockerResponseServerError {
				status_code: 400 | 409,
				..
			}) => held = true,
			Err(err) => return Err(RunnerError::host(err)),
		}
	}

	let volumes = docker
		.list_volumes(Some(ListVolumesOptions {
			filters: Some(owner),
		}))
		.await
		.map_err(RunnerError::host)?
		.volumes
		.unwrap_or_default();
	for volume in volumes {
		match docker
			.remove_volume(&volume.name, None::<RemoveVolumeOptions>)
			.await
		{
			Ok(()) |
			Err(DockerError::DockerResponseServerError {
				status_code: 404, ..
			}) => {}
			Err(DockerError::DockerResponseServerError {
				status_code: 409, ..
			}) => held = true,
			Err(err) => return Err(RunnerError::host(err)),
		}
	}

	Ok(if held {
		ReconcileOutcome::RequeueAfter(Duration::from_secs(2))
	} else {
		ReconcileOutcome::Done
	})
}

/// What Docker has of a deployment, or `None` if it has nothing.
pub(crate) async fn observe(
	DockerRunner {
		docker, settings, ..
	}: &DockerRunner,
	deployment_id: Uuid,
) -> Result<Option<ObservedDeployment>, RunnerError> {
	let owner = HashMap::from([(
		String::from("label"),
		crate::utils::object_labels(Key::Deployment(deployment_id))
			.into_iter()
			.map(|(key, value)| format!("{key}={value}"))
			.collect(),
	)]);

	let service = docker
		.list_services(Some(ListServicesOptions {
			filters: Some(owner.clone()),
			status: Some(true),
		}))
		.await
		.map_err(RunnerError::host)?
		.into_iter()
		.next();
	let configs = docker
		.list_configs(Some(ListConfigsOptions {
			filters: Some(owner.clone()),
		}))
		.await
		.map_err(RunnerError::host)?
		.into_iter()
		.filter_map(|config| config.spec?.name)
		.collect::<BTreeSet<_>>();

	let Some(service) = service else {
		// Nothing runs. Whatever is left of it is waiting to be deleted.
		let volumes = docker
			.list_volumes(Some(ListVolumesOptions {
				filters: Some(owner),
			}))
			.await
			.map_err(RunnerError::host)?
			.volumes
			.unwrap_or_default();
		return Ok(
			(!configs.is_empty() || !volumes.is_empty()).then_some(ObservedDeployment {
				applied_spec: AppliedSpec::Incomplete,
				status: ObservedDeploymentStatus::Stopped,
			}),
		);
	};

	let label = service
		.spec
		.as_ref()
		.and_then(|spec| spec.labels.as_ref())
		.and_then(|labels| labels.get("patr.specHash"))
		.cloned();
	let mounted = service
		.spec
		.as_ref()
		.and_then(|spec| spec.task_template.as_ref())
		.and_then(|task| task.container_spec.as_ref())
		.and_then(|container| container.configs.as_ref())
		.into_iter()
		.flatten()
		.filter_map(|config| config.config_name.clone())
		.collect::<BTreeSet<_>>();
	// The configs that exist for this deployment should be exactly the ones
	// its service mounts. Anything else means it isn't fully applied.
	let applied_spec = match label {
		Some(spec_hash) if configs == mounted => AppliedSpec::Complete(spec_hash),
		_ => AppliedSpec::Incomplete,
	};

	let running = service
		.service_status
		.as_ref()
		.and_then(|status| status.running_tasks)
		.unwrap_or(0);
	let desired = service
		.service_status
		.as_ref()
		.and_then(|status| status.desired_tasks)
		.unwrap_or(0);
	if desired == 0 && running == 0 {
		return Ok(Some(ObservedDeployment {
			applied_spec,
			status: ObservedDeploymentStatus::Stopped,
		}));
	}

	let tasks = docker
		.list_tasks(Some(ListTasksOptions {
			filters: Some(HashMap::from([(
				String::from("service"),
				vec![format!("patr-{deployment_id}")],
			)])),
		}))
		.await
		.map_err(RunnerError::host)?;
	let mut unhealthy = owner;
	unhealthy.insert(String::from("health"), vec![String::from("unhealthy")]);
	let unhealthy_containers = docker
		.list_containers(Some(ListContainersOptions {
			filters: Some(unhealthy),
			..Default::default()
		}))
		.await
		.map_err(RunnerError::host)?;

	// A task is of the service's current spec if it was made from the same
	// template. Others are history from earlier specs. Timestamps can't tell:
	// Swarm moves the service's `UpdatedAt` on its own, sometimes to just after
	// its first task was created. `Runtime` is left out because Docker only
	// fills it in on the task.
	let template = service
		.spec
		.as_ref()
		.and_then(|spec| spec.task_template.clone())
		.map(|template| TaskSpec {
			runtime: None,
			..template
		});
	let current_tasks = tasks
		.iter()
		.filter(|task| task.service_id.is_some() && task.service_id == service.id)
		.filter(|task| {
			task.spec.clone().map(|spec| TaskSpec {
				runtime: None,
				..spec
			}) == template
		})
		.filter_map(|task| task.status.as_ref())
		.collect::<Vec<_>>();
	let has_task = |state: TaskState, text: &str| {
		current_tasks.iter().any(|status| {
			status.state == Some(state) &&
				[&status.err, &status.message]
					.into_iter()
					.flatten()
					.any(|message| message.contains(text))
		})
	};
	let updating = service
		.update_status
		.as_ref()
		.and_then(|status| status.state)
		.is_some_and(|state| state == ServiceUpdateStatusStateEnum::UPDATING);

	// A node rejects a task for more than one reason, and Docker only says why
	// in prose that differs between its image stores. The registry answers in
	// status codes, so when a task was rejected, it is asked for the image:
	// one that isn't there, or that the runner may not pull, is why.
	//
	// Only while the service is short of its tasks, and only for a recent
	// rejection: Swarm keeps a rejected task in its history long after the
	// deployment has recovered, and a running deployment whose tag has since
	// been deleted hasn't failed a pull.
	let image_pull_failed = if running < desired &&
		current_tasks
			.iter()
			.filter(|status| status.state == Some(TaskState::REJECTED))
			.any(|status| {
				status
					.timestamp
					.is_some_and(|at| at >= OffsetDateTime::now_utc() - constants::CRASHING_WINDOW)
			}) &&
		let Some(image) = service
			.spec
			.as_ref()
			.and_then(|spec| spec.task_template.as_ref())
			.and_then(|task| task.container_spec.as_ref())
			.and_then(|container| container.image.as_ref())
	{
		let registry_auth = image
			.starts_with(&format!("{CONTAINER_REGISTRY_URL}/"))
			.then(|| DockerCredentials {
				username: Some("patr".to_string()),
				password: Some(settings.api_token.0.token().to_string()),
				serveraddress: Some(String::from(CONTAINER_REGISTRY_URL)),
				..Default::default()
			});
		matches!(
			tokio::time::timeout(
				constants::REGISTRY_LOOKUP_TIMEOUT,
				docker.inspect_registry_image(image, registry_auth),
			)
			.await,
			Ok(Err(DockerError::DockerResponseServerError {
				status_code: 401 | 403 | 404,
				..
			}))
		)
	} else {
		false
	};

	// The first rule that matches wins.
	let status = if has_task(TaskState::PENDING, "unsupported platform") {
		ObservedDeploymentStatus::InvalidArchitecture
	} else if image_pull_failed {
		ObservedDeploymentStatus::ImagePullFailed
	} else if !unhealthy_containers.is_empty() || has_task(TaskState::FAILED, "unhealthy") {
		ObservedDeploymentStatus::HealthCheckFailing
	} else if current_tasks
		.iter()
		.filter(|status| matches!(status.state, Some(TaskState::FAILED | TaskState::REJECTED)))
		.filter(|status| {
			status
				.timestamp
				.is_some_and(|at| at >= OffsetDateTime::now_utc() - constants::CRASHING_WINDOW)
		})
		.count() >=
		2
	{
		ObservedDeploymentStatus::Crashing
	} else if running < desired || updating {
		ObservedDeploymentStatus::Deploying
	} else {
		ObservedDeploymentStatus::Running
	};

	Ok(Some(ObservedDeployment {
		applied_spec,
		status,
	}))
}
