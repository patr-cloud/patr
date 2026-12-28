use std::collections::HashMap;

use bollard::{
	Docker,
	models::{Mount, MountType},
	service::{
		NetworkAttachmentConfig,
		ServiceSpec,
		ServiceSpecMode,
		TaskSpec,
		TaskSpecContainerSpec,
		TaskSpecContainerSpecConfigs,
		TaskSpecContainerSpecFile1,
	},
};
use common::runner::controller::spec_hash;

use crate::prelude::*;

/// Ensure the Grafana Alloy log collector service is running with the latest
/// config. Creates or updates the Alloy Docker config and global Swarm service,
/// and returns the name of the config it mounts.
pub async fn reconcile(
	docker: &Docker,
	settings: &RunnerSettings<DockerSettings>,
	hash: &str,
) -> Result<String, RunnerError> {
	let alloy_config_text = generate_alloy_config(settings);

	// Create or reuse the Docker config for Alloy (content-hash naming)
	let (alloy_config_id, alloy_config_name) = crate::utils::ensure_config(
		docker,
		constants::ALLOY_CONFIG_NAME,
		crate::utils::object_labels(Key::System),
		alloy_config_text,
	)
	.await?;

	let host_ip = docker
		.inspect_network("bridge", None)
		.await
		.ok()
		.and_then(|network| network.ipam)
		.and_then(|ipam| ipam.config)
		.and_then(|configs| configs.into_iter().next())
		.and_then(|config| config.gateway)
		.unwrap_or_else(|| String::from("172.17.0.1"));

	// When Docker keeps its images in containerd, cAdvisor asks containerd
	// about each container, so Alloy gets its socket, wherever Docker says it
	// is. Docker 26 doesn't say.
	let containerd_socket = docker
		.info()
		.await
		.map_err(RunnerError::host)?
		.containerd
		.and_then(|containerd| containerd.address);

	// Build the global Alloy service spec
	let networks = Some(vec![NetworkAttachmentConfig {
		target: Some(String::from(constants::INGRESS_NETWORK_NAME)),
		aliases: Some(vec![String::from("patr-alloy")]),
		driver_opts: None,
	}]);

	let service_spec = ServiceSpec {
		name: Some(String::from(constants::ALLOY_SERVICE_NAME)),
		// Set by `ensure_service`, which adds the spec hash to them
		labels: None,
		task_template: Some(TaskSpec {
			container_spec: Some(TaskSpecContainerSpec {
				image: Some(String::from(constants::ALLOY_IMAGE)),
				labels: Some(crate::utils::object_labels(Key::System)),
				command: Some(vec![
					String::from("alloy"),
					String::from("run"),
					String::from("/etc/alloy/config.alloy"),
				]),
				hosts: Some(vec![format!("{host_ip} host.docker.internal")]),
				configs: Some(vec![TaskSpecContainerSpecConfigs {
					file: Some(TaskSpecContainerSpecFile1 {
						name: Some(String::from("/etc/alloy/config.alloy")),
						mode: Some(0o444),
						uid: Some(String::from("0")),
						gid: Some(String::from("0")),
					}),
					config_id: Some(alloy_config_id),
					config_name: Some(alloy_config_name.clone()),
					runtime: None,
				}]),
				mounts: Some(
					containerd_socket
						.clone()
						.map(|socket| Mount {
							target: Some(String::from(constants::ALLOY_CONTAINERD_SOCKET)),
							source: Some(socket),
							typ: Some(MountType::BIND),
							read_only: Some(true),
							..Default::default()
						})
						.into_iter()
						.chain([
							Mount {
								target: Some(String::from("/var/run/docker.sock")),
								source: Some(String::from("/var/run/docker.sock")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
							// node_exporter reads these host paths (matches the
							// rootfs_path / procfs_path / sysfs_path options below).
							Mount {
								target: Some(String::from("/host/proc")),
								source: Some(String::from("/proc")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
							Mount {
								target: Some(String::from("/host/sys")),
								source: Some(String::from("/sys")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
							Mount {
								target: Some(String::from("/host/root")),
								source: Some(String::from("/")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
							// cAdvisor has no path-override options; it expects the
							// host cgroup hierarchy and rootfs at standard locations.
							Mount {
								target: Some(String::from("/sys")),
								source: Some(String::from("/sys")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
							Mount {
								target: Some(String::from("/rootfs")),
								source: Some(String::from("/")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
							Mount {
								target: Some(String::from("/var/lib/docker")),
								source: Some(String::from("/var/lib/docker")),
								typ: Some(MountType::BIND),
								read_only: Some(true),
								..Default::default()
							},
						])
						.collect(),
				),
				..Default::default()
			}),
			networks,
			..Default::default()
		}),
		mode: Some(ServiceSpecMode {
			global: Some(HashMap::new()),
			..Default::default()
		}),
		..Default::default()
	};

	// Create or update the Alloy service
	crate::utils::ensure_service(
		docker,
		service_spec,
		&spec_hash(&(hash, constants::ALLOY_IMAGE, &containerd_socket))?,
	)
	.await?;

	Ok(alloy_config_name)
}

/// Generate the Alloy configuration string with interpolated values.
fn generate_alloy_config(
	RunnerSettings {
		instance,
		workspace_id,
		runner_id,
		api_token,
		environment,
		..
	}: &RunnerSettings<DockerSettings>,
) -> String {
	let loki_url = match (instance, environment) {
		(Instance::SelfHosted(_), _) => instance.loki(),
		(Instance::Cloud, RunningEnvironment::Production) => {
			String::from("https://loki.patr.cloud")
		}
		(Instance::Cloud, RunningEnvironment::Development) => {
			String::from("http://host.docker.internal:3003")
		}
	};

	let mimir_url = match (instance, environment) {
		(Instance::SelfHosted(_), _) => instance.mimir(),
		(Instance::Cloud, RunningEnvironment::Production) => {
			String::from("https://mimir.patr.cloud")
		}
		(Instance::Cloud, RunningEnvironment::Development) => {
			String::from("http://host.docker.internal:3005")
		}
	};

	format!(
		r#"
discovery.docker "patr" {{
  host = "unix:///var/run/docker.sock"
  filter {{
    name = "label"
    values = ["patr.owner"]
  }}
}}

discovery.relabel "patr" {{
  targets = discovery.docker.patr.targets

  // Leave out the runner's own containers, whose owner is `system`.
  rule {{
    source_labels = ["__meta_docker_container_label_patr_owner"]
    regex         = "deployment/.+"
    action        = "keep"
  }}
  rule {{
    source_labels = ["__meta_docker_container_label_patr_owner"]
    regex         = "deployment/(.+)"
    target_label  = "deployment_id"
  }}
  rule {{
    target_label = "runner_id"
    replacement  = "{runner_id}"
  }}
  rule {{
    target_label = "workspace_id"
    replacement  = "{workspace_id}"
  }}
  rule {{
    target_label = "source"
    replacement  = "deployment"
  }}
}}

loki.source.docker "patr" {{
  host       = "unix:///var/run/docker.sock"
  targets    = discovery.relabel.patr.output
  forward_to = [loki.write.patr.receiver]
}}

loki.write "patr" {{
  endpoint {{
    url = "{loki_url}/loki/api/v1/push"
    batch_size = "4MiB"

    basic_auth {{
      username = "{runner_id}"
      password = "{api_token}"
    }}
  }}
}}

prometheus.exporter.unix "system" {{
  rootfs_path = "/host/root"
  procfs_path = "/host/proc"
  sysfs_path  = "/host/sys"
}}

prometheus.scrape "system" {{
  targets    = prometheus.exporter.unix.system.targets
  forward_to = [prometheus.relabel.system.receiver]
}}

prometheus.relabel "system" {{
  forward_to = [prometheus.remote_write.mimir.receiver]

  rule {{
    target_label = "runner_id"
    replacement  = "{runner_id}"
  }}
  rule {{
    target_label = "workspace_id"
    replacement  = "{workspace_id}"
  }}
  rule {{
    target_label = "source"
    replacement  = "runner"
  }}
}}

prometheus.exporter.cadvisor "containers" {{
  docker_host = "unix:///var/run/docker.sock"
  docker_only = true
  store_container_labels = true
  // Only the groups the relabel rules below keep. Left to its defaults,
  // cAdvisor also measures disk usage by walking every container's whole
  // filesystem, for a metric that is dropped.
  enabled_metrics = ["cpu", "memory", "network", "diskIO", "oom_event"]
}}

prometheus.scrape "containers" {{
  targets    = prometheus.exporter.cadvisor.containers.targets
  forward_to = [prometheus.relabel.containers.receiver]
  scrape_interval = "15s"
}}

prometheus.relabel "containers" {{
  forward_to = [prometheus.remote_write.mimir.receiver]

  rule {{
    source_labels = ["container_label_patr_owner"]
    regex         = "deployment/(.+)"
    target_label  = "deployment_id"
  }}

  rule {{
    source_labels = ["__name__"]
    regex         = "container_cpu_usage_seconds_total"
    target_label  = "__name__"
    replacement   = "patr_container_cpu_usage_seconds_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_cpu_cfs_throttled_seconds_total"
    target_label  = "__name__"
    replacement   = "patr_container_cpu_throttled_seconds_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_memory_working_set_bytes"
    target_label  = "__name__"
    replacement   = "patr_container_memory_used_bytes"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_spec_memory_limit_bytes"
    target_label  = "__name__"
    replacement   = "patr_container_memory_limit_bytes"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_network_receive_bytes_total"
    target_label  = "__name__"
    replacement   = "patr_container_network_rx_bytes_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_network_transmit_bytes_total"
    target_label  = "__name__"
    replacement   = "patr_container_network_tx_bytes_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_fs_reads_bytes_total"
    target_label  = "__name__"
    replacement   = "patr_container_disk_read_bytes_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_fs_writes_bytes_total"
    target_label  = "__name__"
    replacement   = "patr_container_disk_write_bytes_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "container_oom_events_total"
    target_label  = "__name__"
    replacement   = "patr_container_oom_kills_total"
  }}

  rule {{
    target_label = "runner_id"
    replacement  = "{runner_id}"
  }}
  rule {{
    target_label = "workspace_id"
    replacement  = "{workspace_id}"
  }}
  rule {{
    target_label = "source"
    replacement  = "deployment"
  }}

  // Drop orphan cgroup series (root cgroup, Alloy itself, non-Patr
  // containers) that don't belong to a Patr deployment.
  rule {{
    source_labels = ["container_label_patr_owner"]
    regex         = "deployment/.+"
    action        = "keep"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "patr_.*"
    action        = "keep"
  }}

  // `job` is a constant ("integrations/cadvisor") and `id` is just the
  // cgroup path, redundant with deployment_id once the keep above passes.
  rule {{
    action = "labeldrop"
    regex  = "job|id"
  }}
}}

prometheus.scrape "ingress" {{
  targets = [{{
    __address__ = "patr-ingress:9180",
  }}]
  forward_to = [prometheus.relabel.ingress.receiver]
  scrape_interval = "15s"
}}

prometheus.relabel "ingress" {{
  forward_to = [prometheus.remote_write.mimir.receiver]

  rule {{
    source_labels = ["host"]
    regex         = "\\d+-([a-f0-9]+)\\.onpatr\\.cloud"
    target_label  = "deployment_id"
  }}

  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_requests_total"
    target_label  = "__name__"
    replacement   = "patr_ingress_requests_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_request_duration_seconds(.*)"
    target_label  = "__name__"
    replacement   = "patr_ingress_request_duration_seconds${{1}}"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_response_duration_seconds(.*)"
    target_label  = "__name__"
    replacement   = "patr_ingress_response_duration_seconds${{1}}"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_request_errors_total"
    target_label  = "__name__"
    replacement   = "patr_ingress_request_errors_total"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_requests_in_flight"
    target_label  = "__name__"
    replacement   = "patr_ingress_requests_in_flight"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_request_size_bytes(.*)"
    target_label  = "__name__"
    replacement   = "patr_ingress_request_size_bytes${{1}}"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "caddy_http_response_size_bytes(.*)"
    target_label  = "__name__"
    replacement   = "patr_ingress_response_size_bytes${{1}}"
  }}

  rule {{
    target_label = "runner_id"
    replacement  = "{runner_id}"
  }}
  rule {{
    target_label = "workspace_id"
    replacement  = "{workspace_id}"
  }}
  rule {{
    target_label = "source"
    replacement  = "deployment"
  }}

  // Only keep ingress series whose host header parsed to a deployment_id.
  rule {{
    source_labels = ["deployment_id"]
    regex         = ".+"
    action        = "keep"
  }}
  rule {{
    source_labels = ["__name__"]
    regex         = "patr_.*"
    action        = "keep"
  }}

  rule {{
    action = "labeldrop"
    regex  = "job"
  }}
}}

prometheus.remote_write "mimir" {{
  endpoint {{
    url = "{mimir_url}/api/v1/push"

    basic_auth {{
      username = "{runner_id}"
      password = "{api_token}"
    }}
  }}
}}
"#,
		runner_id = runner_id,
		workspace_id = workspace_id,
		loki_url = loki_url,
		mimir_url = mimir_url,
		api_token = api_token.0.token(),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The Alloy config of a runner of `instance` that runs in `environment`.
	fn alloy_config(instance: Instance, environment: RunningEnvironment) -> String {
		generate_alloy_config(&RunnerSettings {
			instance,
			workspace_id: Uuid::nil(),
			runner_id: Uuid::nil(),
			api_token: "test-token".parse().unwrap(),
			user_agent: "docker-tests/0.1.0".parse().unwrap(),
			environment,
			database: DatabaseConfig {
				file: String::from("runner.db"),
				connection_limit: 5,
			},
			data: DockerSettings {
				docker_swarm_listen_addr: String::from("127.0.0.1:2377"),
				ingress_http_listen_port: 80,
				ingress_https_listen_port: 443,
				runner_exposure_type: RunnerExposureType::Private,
				enable_ipv6: true,
			},
		})
	}

	/// Where a config has Alloy push to: logs first, then metrics.
	fn push_urls(config: &str) -> Vec<&str> {
		config
			.lines()
			.filter_map(|line| line.trim().strip_prefix("url = "))
			.collect()
	}

	/// On Patr Cloud, Alloy pushes where it did before a runner had an
	/// instance, which the environment alone decides: to Patr Cloud in
	/// production, and to the API on the host in development, in a debug and a
	/// release build alike.
	#[test]
	fn a_cloud_runner_pushes_where_its_environment_says() {
		assert_eq!(
			push_urls(&alloy_config(
				Instance::Cloud,
				RunningEnvironment::Production
			)),
			[
				r#""https://loki.patr.cloud/loki/api/v1/push""#,
				r#""https://mimir.patr.cloud/api/v1/push""#,
			]
		);
		assert_eq!(
			push_urls(&alloy_config(
				Instance::Cloud,
				RunningEnvironment::Development
			)),
			[
				r#""http://host.docker.internal:3003/loki/api/v1/push""#,
				r#""http://host.docker.internal:3005/api/v1/push""#,
			]
		);
	}

	/// A self-hosted instance serves its log and metric proxies under `/loki`
	/// and `/mimir`, and that is where Alloy pushes, whatever the environment.
	#[test]
	fn a_self_hosted_runner_pushes_to_its_instance() {
		for environment in [
			RunningEnvironment::Production,
			RunningEnvironment::Development,
		] {
			assert_eq!(
				push_urls(&alloy_config(
					"https://patr.example.com".parse().unwrap(),
					environment
				)),
				[
					r#""https://patr.example.com/loki/loki/api/v1/push""#,
					r#""https://patr.example.com/mimir/api/v1/push""#,
				]
			);
		}
	}
}
