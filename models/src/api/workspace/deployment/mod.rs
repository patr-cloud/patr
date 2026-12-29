use std::{collections::BTreeMap, convert::Infallible, str::FromStr};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use ts_rs::TS;

/// The history of a deployment's deploys. This contains the image digest and
/// the timestamp of when the deploy was created
pub mod deploy_history;

/// The endpoint to create a deployment
mod create_deployment;
/// The endpoint to delete a deployment
mod delete_deployment;
/// The endpoint to get the details of a deployment
mod get_deployment_info;
/// The endpoint to get the logs of a deployment
mod get_deployment_logs;
/// The endpoint to get the metrics of a deployment
mod get_deployment_metric;
/// The endpoint to list all the machine types for deployments
mod list_all_deployment_machine_type;
/// The endpoint to list all the deployments in a workspace
mod list_deployment;
/// The endpoint to start a deployment
mod start_deployment;
/// The endpoint to stop a deployment
mod stop_deployment;
/// The endpoint to stream the logs of a deployment
mod stream_deployment_logs;
/// The endpoint to update a deployment's details
mod update_deployment;

pub use self::{
	create_deployment::*,
	delete_deployment::*,
	get_deployment_info::*,
	get_deployment_logs::*,
	get_deployment_metric::*,
	list_all_deployment_machine_type::*,
	list_deployment::*,
	start_deployment::*,
	stop_deployment::*,
	stream_deployment_logs::*,
	update_deployment::*,
};
use crate::prelude::*;

/// The type of machine a deployment can run on.
///
/// This can be classified by the number of CPU and Memory allocated to the
/// deployment. The machine type can be used to classify the deployment based on
/// the resources it requires.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
pub struct DeploymentMachineType {
	/// The number of CPU nodes allocated to the deployment. This is the number
	/// of vCPUs in case of cloud deployments and the number of physical CPUs in
	/// case of on-prem deployments.
	pub cpu_count: u16,
	/// The amount of memory allocated to the deployment. This is the amount of
	/// RAM in 0.25 GB increments. So for a 4 GB machine, the memory count will
	/// be 16. This is the same for both cloud and on-prem deployments
	pub memory_count: u32,
}

/// Deployment information
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ListableResource, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct Deployment {
	/// Name of the deployment
	pub name: String,
	/// The registry of the image the deployment is running. This can be either
	/// the patr registry or an external registry. If it is the patr registry,
	/// the repository ID will be provided, else the registry URL and image name
	/// will be provided
	#[serde(flatten)]
	#[search(ty = "custom", name = "DeploymentRegistry")]
	pub registry: DeploymentRegistry,
	/// The image tag of the deployment
	/// Example: 'latest', 'stable'
	pub image_tag: String,
	/// The status of the deployment
	#[search(ty = "enum", name = "DeploymentStatus")]
	pub status: DeploymentStatus,
	/// Whether the deployment should be running. Only creating, starting and
	/// stopping the deployment change it
	#[search(skip)]
	pub should_run: bool,
	/// The runner the deployment is running on
	#[search(ty = "resource", resource = "Runner")]
	pub runner: Uuid,
	/// The deployment machine type ID
	/// Machine type can be classified by CPU and Memory nodes
	#[search(skip)]
	pub machine_type: Uuid,
	/// The current image digest the deployment is running
	pub current_live_digest: Option<String>,
}

/// Deployment running details
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentRunningDetails {
	/// if the deployment should deploy as soon as a new image digest is pushed
	pub deploy_on_push: bool,
	/// The minimum number node a deployment should maintain
	pub min_horizontal_scale: u16,
	/// The maximum number of node deployment can scale up to at peak resource
	/// requirement
	pub max_horizontal_scale: u16,
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	/// List of deployment port number of its type
	pub ports: BTreeMap<StringifiedU16, ExposedPortType>,
	/// List of environment variables are values
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub environment_variables: BTreeMap<String, EnvironmentVariableValue>,
	/// The startup probe of a deployment if any
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub startup_probe: Option<DeploymentProbe>,
	/// The liveness probe of a deployment if any
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub liveness_probe: Option<DeploymentProbe>,
	/// The config map attached to a deployment
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub config_mounts: BTreeMap<String, Base64String>,
	/// Directories inside the container whose contents survive restarts,
	/// redeploys and image changes. Keyed by absolute mount path.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub volumes: BTreeMap<String, VolumeConfig>,
}

/// Per-volume configuration.
///
/// Deliberately empty today. `name`, `size` and a workspace-volume reference
/// can be added as optional fields without breaking the wire format. Declared
/// with braces rather than as a unit struct — a unit struct serializes to
/// `null`, which would break exactly that promise.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct VolumeConfig {}

/// The type of environment variable
/// The keys can either have a string as a value or a secret
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, JsonSchema, TS)]
#[serde(untagged)]
pub enum EnvironmentVariableValue {
	/// String
	String(String),
	/// Secret
	#[serde(rename_all = "camelCase")]
	Secret {
		/// The secret ID of the referred secret
		from_secret: Uuid,
	},
}

impl EnvironmentVariableValue {
	/// Check if the environment variable is a raw string
	#[must_use]
	pub fn is_string(&self) -> bool {
		matches!(self, Self::String { .. })
	}

	/// Check if the environment variable is a secret
	#[must_use]
	pub fn is_secret(&self) -> bool {
		matches!(self, Self::Secret { .. })
	}

	/// Get the secret ID
	#[must_use]
	pub fn secret_id(&self) -> Option<Uuid> {
		match self {
			Self::String(_) => None,
			Self::Secret { from_secret } => Some(*from_secret),
		}
	}

	/// Get the string value, if it is a raw string
	#[must_use]
	pub fn value(&self) -> Option<&String> {
		match self {
			Self::String(value) => Some(value),
			Self::Secret { .. } => None,
		}
	}
}

/// Validates a deployment's running details. The runner hands the container
/// each environment variable as a `KEY=value` string and refuses blank ones, so
/// a key can't be empty or hold `=`, whitespace or NUL, and a value can't be
/// blank or hold NUL. A path can't be both a config mount and a volume either —
/// Docker would refuse the duplicate mount point at deploy time, so catch it at
/// create time. Nested paths are fine, and a volume path's shape is enforced by
/// the `deployment_volume` CHECK constraint.
///
/// # Errors
/// Returns an error naming the first environment variable that breaks a rule,
/// or the first path claimed by both a config mount and a volume.
pub fn validate_running_details(
	details: DeploymentRunningDetails,
) -> Result<DeploymentRunningDetails, preprocess::Error> {
	for (key, value) in &details.environment_variables {
		if key.is_empty() || key.contains(|c: char| c == '=' || c == '\0' || c.is_whitespace()) {
			return Err(preprocess::Error::new(format!(
				"Invalid environment variable name `{key}`"
			)));
		}
		if value
			.value()
			.is_some_and(|value| value.trim().is_empty() || value.contains('\0'))
		{
			return Err(preprocess::Error::new(format!(
				"Environment variable `{key}` can't be blank"
			)));
		}
	}

	if let Some(path) = details
		.config_mounts
		.keys()
		.find(|path| details.volumes.contains_key(*path))
	{
		return Err(preprocess::Error::new(format!(
			"`{path}` is both a config mount and a volume"
		)));
	}

	Ok(details)
}

impl FromStr for EnvironmentVariableValue {
	type Err = Infallible;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		Ok(Self::String(s.to_string()))
	}
}

/// The type of exposed port
#[derive(
	Eq,
	Hash,
	Debug,
	Clone,
	PartialEq,
	Serialize,
	JsonSchema,
	Deserialize,
	strum::EnumString,
	strum::Display,
	strum::VariantNames,
	TS,
)]
#[strum(serialize_all = "camelCase")]
#[serde(rename_all = "camelCase")]
#[cfg_attr(
	not(target_arch = "wasm32"),
	derive(sqlx::Type),
	sqlx(type_name = "EXPOSED_PORT_TYPE", rename_all = "lowercase")
)]
pub enum ExposedPortType {
	/// HTTP
	Http,
}

/// The deployment startup/liveness probe
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema, TS)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentProbe {
	/// The port the probe will be using
	pub port: u16,
	/// The path of the file to the probe commands
	pub path: String,
}

/// Deployment registry
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, JsonSchema, TS)]
#[serde(tag = "registryType", rename_all = "camelCase")]
pub enum DeploymentRegistry {
	/// Patr registry offered by patr
	#[serde(rename_all = "camelCase")]
	Internal {
		/// Repo ID
		repository_id: Uuid,
	},
	/// Docker registry
	#[serde(rename_all = "camelCase")]
	External {
		/// Registry
		registry: String,
		/// Image name
		image_name: String,
	},
}

impl DeploymentRegistry {
	/// Patr registry
	#[must_use]
	pub fn is_internal(&self) -> bool {
		matches!(self, Self::Internal { .. })
	}

	/// External registry
	#[must_use]
	pub fn is_external(&self) -> bool {
		matches!(self, Self::External { .. })
	}

	/// Get the external registry's host
	#[must_use]
	pub fn registry(&self) -> Option<String> {
		match self {
			Self::Internal { .. } => None,
			Self::External { registry, .. } => Some(registry.clone()),
		}
	}

	/// Get the registry's repository ID
	#[must_use]
	pub fn repository_id(&self) -> Option<Uuid> {
		match self {
			Self::Internal { repository_id } => Some(*repository_id),
			Self::External { .. } => None,
		}
	}

	/// Get the registry's image name
	#[must_use]
	pub fn image_name(&self) -> Option<String> {
		match self {
			Self::Internal { .. } => None,
			Self::External { image_name, .. } => Some(image_name.clone()),
		}
	}
}

/// All the possible deployment status a deployment can be
/// in during its life cycle: the status its runner observed it in, or one the
/// API derives from the deployment's `should_run` and its runner's connection
#[derive(
	Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, JsonSchema, strum::Display, TS,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case")]
pub enum DeploymentStatus {
	/// Deployment has been asked to stop, and is still running
	Stopping,
	/// The deployment's runner is not reachable
	Unreachable,
	/// The status the deployment's runner observed it in
	#[serde(untagged)]
	#[strum(transparent)]
	Observed(ObservedDeploymentStatus),
}

impl FromStr for DeploymentStatus {
	type Err = strum::ParseError;

	fn from_str(value: &str) -> Result<Self, Self::Err> {
		if value.eq_ignore_ascii_case("stopping") {
			Ok(Self::Stopping)
		} else if value.eq_ignore_ascii_case("unreachable") {
			Ok(Self::Unreachable)
		} else {
			value.parse().map(Self::Observed)
		}
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl sqlx::Type<sqlx::Postgres> for DeploymentStatus {
	fn type_info() -> sqlx::postgres::PgTypeInfo {
		sqlx::postgres::PgTypeInfo::with_name("DEPLOYMENT_STATUS")
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl sqlx::postgres::PgHasArrayType for DeploymentStatus {
	fn array_type_info() -> sqlx::postgres::PgTypeInfo {
		sqlx::postgres::PgTypeInfo::array_of("DEPLOYMENT_STATUS")
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl sqlx::Encode<'_, sqlx::Postgres> for DeploymentStatus {
	fn encode_by_ref(
		&self,
		buf: &mut sqlx::postgres::PgArgumentBuffer,
	) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
		<&str as sqlx::Encode<sqlx::Postgres>>::encode(self.to_string().as_str(), buf)
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl<'r> sqlx::Decode<'r, sqlx::Postgres> for DeploymentStatus {
	fn decode(value: sqlx::postgres::PgValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
		Ok(<&str as sqlx::Decode<sqlx::Postgres>>::decode(value)?.parse()?)
	}
}

/// The status a runner observes a deployment in, and reports upstream. The
/// public [`DeploymentStatus`] is derived from this and the deployment's
/// `should_run`
#[derive(
	Debug,
	Clone,
	Copy,
	Serialize,
	Deserialize,
	PartialEq,
	Eq,
	Hash,
	JsonSchema,
	strum::Display,
	strum::EnumString,
	TS,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "snake_case", ascii_case_insensitive)]
#[cfg_attr(
	not(target_arch = "wasm32"),
	derive(sqlx::Type),
	sqlx(type_name = "OBSERVED_DEPLOYMENT_STATUS", rename_all = "snake_case")
)]
pub enum ObservedDeploymentStatus {
	/// Deployment is deploying
	Deploying,
	/// Deployment is running
	Running,
	/// The deployment's containers keep exiting
	Crashing,
	/// The deployment's health check is failing
	HealthCheckFailing,
	/// The runner couldn't pull the deployment's image
	ImagePullFailed,
	/// The deployment's image has no build for the runner's platform
	InvalidArchitecture,
	/// The runner failed to apply the deployment
	Errored,
	/// Deployment has stopped
	Stopped,
	/// A status this version doesn't know about. Never stored
	#[serde(other)]
	Unknown,
}

/// The set of available per-deployment metric names. Used as a path parameter
/// in the metrics endpoint to select which metric to query.
#[derive(
	Debug,
	Clone,
	Serialize,
	Deserialize,
	PartialEq,
	Eq,
	PartialOrd,
	Ord,
	TS,
	strum::Display,
	strum::EnumString,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum DeploymentMetricName {
	/// Requests per second
	IngressRps,
	/// Full round-trip latency, 50th percentile
	IngressLatencyP50,
	/// Full round-trip latency, 95th percentile
	IngressLatencyP95,
	/// Full round-trip latency, 99th percentile
	IngressLatencyP99,
	/// Time to first byte, 50th percentile
	IngressTtfbP50,
	/// Time to first byte, 95th percentile
	IngressTtfbP95,
	/// Time to first byte, 99th percentile
	IngressTtfbP99,
	/// Middleware errors per second
	IngressErrorRate,
	/// 2xx responses per second
	IngressStatus2xx,
	/// 3xx responses per second
	IngressStatus3xx,
	/// 4xx responses per second
	IngressStatus4xx,
	/// 5xx responses per second
	IngressStatus5xx,
	/// Inbound bandwidth (bytes/sec)
	IngressBandwidthIn,
	/// Outbound bandwidth (bytes/sec)
	IngressBandwidthOut,
	/// In-flight requests
	IngressActiveConnections,
	/// Average request body size (bytes)
	IngressRequestBodySize,
	/// Average response body size (bytes)
	IngressResponseBodySize,
	/// Container CPU usage percentage
	ContainerCpuUsage,
	/// Container CPU throttling (seconds)
	ContainerCpuThrottling,
	/// Container memory working set (bytes)
	ContainerMemoryUsed,
	/// Container memory limit (bytes)
	ContainerMemoryLimit,
	/// Container network receive (bytes/sec)
	ContainerNetworkRx,
	/// Container network transmit (bytes/sec)
	ContainerNetworkTx,
	/// Container disk read (bytes/sec)
	ContainerDiskRead,
	/// Container disk write (bytes/sec)
	ContainerDiskWrite,
	/// Container OOM kill count
	ContainerOomKills,
}

/// Deployment logs
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentLog {
	/// Timestamp of a deployment log
	#[ts(type = "Date")]
	pub timestamp: OffsetDateTime,
	/// The logs of a deployment
	pub log: String,
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::{
		CreateDeploymentRequest,
		Deployment,
		DeploymentRegistry,
		DeploymentRunningDetails,
		DeploymentSearchParams,
		DeploymentStatus,
		GetDeploymentInfoResponse,
		ObservedDeploymentStatus,
		VolumeConfig,
		validate_running_details,
	};
	use crate::{
		api::{WithId, workspace::runner::StreamRunnerDataForWorkspaceServerMsg},
		utils::{Base64String, Uuid},
	};

	/// Running details with the given volume and config-mount paths, everything
	/// else defaulted.
	fn details(volumes: &[&str], config_mounts: &[&str]) -> DeploymentRunningDetails {
		DeploymentRunningDetails {
			deploy_on_push: false,
			min_horizontal_scale: 1,
			max_horizontal_scale: 1,
			ports: BTreeMap::new(),
			environment_variables: BTreeMap::new(),
			startup_probe: None,
			liveness_probe: None,
			config_mounts: config_mounts
				.iter()
				.map(|path| ((*path).to_string(), Base64String::from(Vec::new())))
				.collect(),
			volumes: volumes
				.iter()
				.map(|path| ((*path).to_string(), VolumeConfig {}))
				.collect(),
		}
	}

	/// A registry of each kind, with the JSON it's written as.
	fn registries() -> [(DeploymentRegistry, serde_json::Value); 2] {
		[
			(
				DeploymentRegistry::Internal {
					repository_id: Uuid::nil(),
				},
				serde_json::json!({
					"registryType": "internal",
					"repositoryId": "00000000000000000000000000000000",
				}),
			),
			(
				DeploymentRegistry::External {
					registry: "docker.io".to_string(),
					image_name: "library/nginx".to_string(),
				},
				serde_json::json!({
					"registryType": "external",
					"registry": "docker.io",
					"imageName": "library/nginx",
				}),
			),
		]
	}

	/// A deployment on the given registry, everything else fixed.
	fn deployment(registry: DeploymentRegistry) -> WithId<Deployment> {
		WithId::new(
			Uuid::nil(),
			Deployment {
				name: "api".to_string(),
				registry,
				image_tag: "latest".to_string(),
				status: DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
				should_run: true,
				runner: Uuid::nil(),
				machine_type: Uuid::nil(),
				current_live_digest: None,
			},
		)
	}

	/// Asserts that `value` is written with every key of `registry` at its top
	/// level, and reads back as itself.
	fn assert_flattens_registry<T>(value: &T, registry: &serde_json::Value)
	where
		T: std::fmt::Debug + PartialEq + serde::Serialize + serde::de::DeserializeOwned,
	{
		let json = serde_json::to_value(value).unwrap();
		for (key, expected) in registry.as_object().unwrap() {
			assert_eq!(json.get(key), Some(expected), "{key} in {json}");
		}
		assert_eq!(&serde_json::from_value::<T>(json).unwrap(), value);
	}

	#[test]
	fn registry_is_tagged_with_its_type() {
		for (registry, json) in registries() {
			assert_eq!(serde_json::to_value(&registry).unwrap(), json);
			assert_eq!(
				serde_json::from_value::<DeploymentRegistry>(json).unwrap(),
				registry
			);
		}
	}

	#[test]
	fn registry_flattens_into_what_carries_it() {
		for (registry, json) in registries() {
			assert_flattens_registry(&deployment(registry.clone()), &json);
			assert_flattens_registry(
				&GetDeploymentInfoResponse {
					deployment: deployment(registry.clone()),
					running_details: details(&["/data"], &[]),
				},
				&json,
			);
			assert_flattens_registry(
				&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
					deployment: deployment(registry.clone()),
					running_details: details(&["/data"], &[]),
				},
				&json,
			);
			assert_flattens_registry(
				&CreateDeploymentRequest {
					name: "api".to_string(),
					registry,
					image_tag: "latest".to_string(),
					runner: Uuid::nil(),
					machine_type: Uuid::nil(),
					running_details: details(&["/data"], &[]),
					deploy_on_create: true,
				},
				&json,
			);
		}
	}

	#[test]
	fn registry_without_its_type_is_refused() {
		for json in [
			serde_json::json!({
				"registry": "registry.patr.cloud",
				"repositoryId": "00000000000000000000000000000000",
			}),
			serde_json::json!({
				"registry": "docker.io",
				"imageName": "library/nginx",
			}),
			serde_json::json!({
				"registryType": "patrRegistry",
				"repositoryId": "00000000000000000000000000000000",
			}),
			serde_json::json!({
				"registryType": "internal",
				"registry": "registry.patr.cloud",
			}),
			serde_json::json!({
				"registryType": "external",
				"registry": "docker.io",
			}),
			serde_json::json!({
				"registryType": "external",
				"repositoryId": "00000000000000000000000000000000",
			}),
		] {
			assert!(
				serde_json::from_value::<DeploymentRegistry>(json.clone()).is_err(),
				"{json}"
			);
		}
	}

	#[test]
	fn registry_round_trips_in_the_list_search() {
		for (registry, _) in registries() {
			let search = DeploymentSearchParams {
				registry: Some(registry),
				..Default::default()
			};
			let query = serde_qs::to_string(&search).unwrap();
			assert_eq!(
				serde_qs::from_str::<DeploymentSearchParams>(&query).unwrap(),
				search,
				"{query}"
			);
		}
	}

	#[test]
	fn rejects_only_a_config_mount_at_a_volume_path() {
		assert!(validate_running_details(details(&["/data"], &["/data"])).is_err());
		// Nested is fine — Docker mounts it like any other nested mount point.
		assert!(validate_running_details(details(&["/data"], &["/data/config.json"])).is_ok());
		assert!(validate_running_details(details(&["/data", "/data/sub"], &[])).is_ok());
	}

	#[test]
	fn volume_config_serializes_as_empty_object() {
		assert_eq!(
			serde_json::to_string(&details(&["/data"], &[]).volumes).unwrap(),
			r#"{"/data":{}}"#
		);
	}
}
