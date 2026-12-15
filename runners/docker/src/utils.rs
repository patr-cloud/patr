use std::collections::{BTreeSet, HashMap};

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use bollard::{
	Docker,
	auth::DockerCredentials,
	errors::Error as DockerError,
	models::{ConfigSpec, ServiceSpec},
	query_parameters::UpdateServiceOptionsBuilder,
};
use sha2::{Digest as _, Sha256};

use crate::prelude::*;

/// Creates the config holding `data` if it doesn't exist, and returns its ID
/// and name.
///
/// Swarm configs are immutable, so new content gets a new config under a new
/// name: `{base_name}-{sha256(data)[..16]}`. If a config of that name holds
/// something else, the name takes one more character of the hash until it
/// doesn't.
pub async fn ensure_config(
	docker: &Docker,
	base_name: &str,
	labels: HashMap<String, String>,
	data: impl AsRef<[u8]>,
) -> Result<(String, String), RunnerError> {
	let full_hash = Sha256::digest(data.as_ref())
		.iter()
		.map(|byte| format!("{byte:02x}"))
		.collect::<String>();
	// Docker expects `Data` base64-encoded, and returns it that way. bollard
	// doesn't encode it.
	let data = BASE64.encode(data);

	let mut hash_len = 16;
	loop {
		let name = format!("{base_name}-{}", &full_hash[..hash_len]);
		match docker.inspect_config(&name).await {
			Ok(config) => {
				let same_data = config
					.spec
					.as_ref()
					.and_then(|spec| spec.data.as_ref())
					.is_some_and(|existing| existing == &data);
				if same_data || hash_len == full_hash.len() {
					let id = config
						.id
						.ok_or_else(|| RunnerError::host(format!("config `{name}` has no ID")))?;
					return Ok((id, name));
				}
				hash_len += 1;
			}
			Err(DockerError::DockerResponseServerError {
				status_code: 404, ..
			}) => {
				let id = docker
					.create_config(ConfigSpec {
						name: Some(name.clone()),
						labels: Some(labels),
						data: Some(data),
						templating: None,
					})
					.await
					.map_err(RunnerError::host)?
					.id;
				return Ok((id, name));
			}
			Err(err) => return Err(RunnerError::host(err)),
		}
	}
}

/// The labels on everything the runner creates for `owner`.
pub fn object_labels(owner: Key) -> HashMap<String, String> {
	HashMap::from([
		(String::from("managed-by"), String::from("patr")),
		(String::from("patr.owner"), owner.to_string()),
	])
}

/// Creates a service, or updates it if it exists.
pub async fn upsert_service(
	docker: &Docker,
	spec: ServiceSpec,
	registry_auth: Option<DockerCredentials>,
) -> Result<(), RunnerError> {
	let name = spec.name.clone().unwrap_or_default();
	let version = match docker.inspect_service(&name, None).await {
		Ok(service) => service
			.version
			.and_then(|version| version.index)
			.unwrap_or(0),
		Err(DockerError::DockerResponseServerError {
			status_code: 404, ..
		}) => {
			docker
				.create_service(spec, registry_auth)
				.await
				.map_err(RunnerError::host)?;
			return Ok(());
		}
		Err(err) => return Err(RunnerError::host(err)),
	};

	docker
		.update_service(
			&name,
			spec,
			UpdateServiceOptionsBuilder::new()
				.version(i32::try_from(version).map_err(RunnerError::host)?)
				.build(),
			registry_auth,
		)
		.await
		.map_err(RunnerError::host)?;

	Ok(())
}

/// Creates or updates one of the runner's own services, unless it is already
/// as it should be: applied with this hash, and mounting exactly the configs
/// this spec mounts.
pub async fn ensure_service(
	docker: &Docker,
	mut spec: ServiceSpec,
	hash: &str,
) -> Result<(), RunnerError> {
	let mounts = |spec: &ServiceSpec| {
		spec.task_template
			.as_ref()
			.and_then(|task| task.container_spec.as_ref())
			.and_then(|container| container.configs.as_ref())
			.into_iter()
			.flatten()
			.filter_map(|config| config.config_name.clone())
			.collect::<BTreeSet<_>>()
	};

	let name = spec.name.clone().unwrap_or_default();
	match docker.inspect_service(&name, None).await {
		Ok(service) => {
			if let Some(applied) = service.spec &&
				applied
					.labels
					.as_ref()
					.and_then(|labels| labels.get("patr.specHash")) ==
					Some(&String::from(hash)) &&
				mounts(&applied) == mounts(&spec)
			{
				return Ok(());
			}
		}
		Err(DockerError::DockerResponseServerError {
			status_code: 404, ..
		}) => {}
		Err(err) => return Err(RunnerError::host(err)),
	}

	let mut labels = object_labels(Key::System);
	labels.insert(String::from("patr.specHash"), String::from(hash));
	spec.labels = Some(labels);
	upsert_service(docker, spec, None).await
}

/// The Docker volume name backing a deployment volume:
/// `patr-{deployment_id}-{sha256(path)[..16]}`.
///
/// Derived from the *path*, never an ordinal. Config mounts can use ordinals
/// safely because they're stateless; for a volume an ordinal shift would remap
/// a directory's data onto a different directory. Hashing the path also means
/// removing a volume and re-adding the same path finds the same data.
pub fn deployment_volume_name(deployment_id: Uuid, path: &str) -> String {
	let hash = Sha256::digest(path.as_bytes())
		.iter()
		.map(|byte| format!("{byte:02x}"))
		.collect::<String>();
	format!("patr-{deployment_id}-{}", &hash[..16])
}

/// All commonly used constants in the Docker runner.
pub mod constants {
	/// The name of the patr overlay network for service discovery.
	/// NOTE: This must NOT be "ingress" - that's Docker Swarm's built-in
	/// routing mesh network which does not support DNS-based service discovery.
	pub const INGRESS_NETWORK_NAME: &str = "patr-ingress-network";
	/// The name of the ingress service.
	pub const INGRESS_SERVICE_NAME: &str = "patr-ingress";
	/// The name of the volume used to store TLS certs for the ingress service.
	pub const INGRESS_TLS_CERTS_VOLUME_NAME: &str = "patr-ingress-data";
	/// The name of the Cloudflare tunnel service (private runners only).
	pub const TUNNEL_SERVICE_NAME: &str = "patr-tunnel";
	/// The name of the config used to store the cloudflare tunnel token.
	pub const TUNNEL_TOKEN_CONFIG_NAME: &str = "patr-tunnel-token";
	/// The name of the config used to store the ingress configuration for the
	/// runner.
	pub const INGRESS_CONFIG_NAME: &str = "patr-ingress-config";
	/// The name of the Grafana Alloy log collector service.
	pub const ALLOY_SERVICE_NAME: &str = "patr-alloy";
	/// The name of the Docker config for the Alloy configuration.
	pub const ALLOY_CONFIG_NAME: &str = "patr-alloy-config";
	/// How far back a deployment's failed tasks count towards it crashing.
	/// Older failures are history: Swarm keeps them long after a deployment
	/// has recovered.
	pub const CRASHING_WINDOW: std::time::Duration = std::time::Duration::from_secs(5 * 60);
	/// How long asking a registry about an image can take. Reconciles run one
	/// at a time, so a registry that never answers must not hold up the rest.
	pub const REGISTRY_LOOKUP_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
	/// How many times in a row Docker's event stream can fail before the
	/// runner gives up on it.
	pub const MAX_WATCH_FAILURES: u32 = 5;
	/// The image of the ingress service. Like the other images here, it is part
	/// of its service's spec hash, so changing it updates that service alone.
	pub const INGRESS_IMAGE: &str = "caddy:2";
	/// The image of the Cloudflare tunnel service.
	pub const TUNNEL_IMAGE: &str = "cloudflare/cloudflared:latest";
	/// The pinned Grafana Alloy image version.
	pub const ALLOY_IMAGE: &str = "grafana/alloy:v1.22.1";
	/// Where cAdvisor, inside Alloy, looks for containerd's socket.
	pub const ALLOY_CONTAINERD_SOCKET: &str = "/run/containerd/containerd.sock";
}
