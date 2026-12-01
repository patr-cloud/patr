use std::future::Future;

use futures::Stream;
use models::api::workspace::{deployment::*, runner::RunnerExposureType};
use serde::{Serialize, de::DeserializeOwned};

use crate::prelude::*;

/// A deployment's status as the runner tracks it: `Stopped` if the API wants it
/// stopped, otherwise what the runner last saw of it. The API keeps the two
/// apart, as `should_run` and an [`ObservedDeploymentStatus`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
pub enum LocalDeploymentStatus {
	/// The deployment is being deployed
	Deploying,
	/// The deployment is running
	Running,
	/// The deployment is stopped, or should be
	Stopped,
	/// The deployment failed
	Errored,
	/// The deployment's runner can't be reached
	Unreachable,
}

impl LocalDeploymentStatus {
	/// The status the runner aims for, from the API's intent and status
	pub fn desired(should_run: bool, status: DeploymentStatus) -> Self {
		if !should_run {
			return Self::Stopped;
		}
		match status {
			DeploymentStatus::Observed(ObservedDeploymentStatus::Running) => Self::Running,
			DeploymentStatus::Observed(
				ObservedDeploymentStatus::Crashing |
				ObservedDeploymentStatus::HealthCheckFailing |
				ObservedDeploymentStatus::ImagePullFailed |
				ObservedDeploymentStatus::InvalidArchitecture |
				ObservedDeploymentStatus::Errored,
			) => Self::Errored,
			DeploymentStatus::Observed(
				ObservedDeploymentStatus::Deploying |
				ObservedDeploymentStatus::Stopped |
				ObservedDeploymentStatus::Unknown,
			) |
			DeploymentStatus::Stopping |
			DeploymentStatus::Unreachable => Self::Deploying,
		}
	}

	/// The status to report to the API. `None` for `Unreachable`, which only
	/// the API decides
	pub fn observed(self) -> Option<ObservedDeploymentStatus> {
		match self {
			Self::Deploying => Some(ObservedDeploymentStatus::Deploying),
			Self::Running => Some(ObservedDeploymentStatus::Running),
			Self::Stopped => Some(ObservedDeploymentStatus::Stopped),
			Self::Errored => Some(ObservedDeploymentStatus::Errored),
			Self::Unreachable => None,
		}
	}
}

impl From<LocalDeploymentStatus> for DeploymentStatus {
	fn from(status: LocalDeploymentStatus) -> Self {
		status.observed().map_or(Self::Unreachable, Self::Observed)
	}
}

impl std::fmt::Display for LocalDeploymentStatus {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Deploying => write!(f, "deploying"),
			Self::Running => write!(f, "running"),
			Self::Stopped => write!(f, "stopped"),
			Self::Errored => write!(f, "errored"),
			Self::Unreachable => write!(f, "unreachable"),
		}
	}
}

/// This trait is the main trait that the runner needs to implement to run the
/// resources.
pub trait RunnerExecutor: Sized {
	/// The settings type for the runner. This is used to store any additional
	/// settings needed for the runner.
	type Settings: Serialize + DeserializeOwned + Clone + Send + Sync + 'static;

	/// The type that the runner will initialize in the
	/// [`initialize`][RunnerExecutor::initialize] function, and will be passed
	/// to the [`new`][RunnerExecutor::new] function upon each instantiation.
	type InitializedState: Clone + Send + Sync + 'static;

	/// The internal name of the runner. This is used to identify the runner in
	/// tracing and logs.
	#[must_use]
	fn runner_internal_name() -> String {
		std::env::current_exe()
			.ok()
			.and_then(|pb| pb.file_name().map(|f| f.to_string_lossy().to_string()))
			.unwrap_or_else(|| "unknown".to_string())
	}

	/// The exposure type of the runner. This is used to determine how the
	/// runner will expose the resources to the outside world.
	#[must_use]
	fn runner_exposure_type(_: &RunnerSettings<Self::Settings>) -> RunnerExposureType;

	/// This function is called when the runner is initialized. This is where
	/// the runner should initialize any resources it needs to run the
	/// resources. This function is guaranteed to be called only once.
	fn initialize(
		_: &RunnerSettings<Self::Settings>,
	) -> impl Future<Output = Result<Self::InitializedState, RunnerError>> + Send;

	/// This function is called when the runner is constructed. This function
	/// will be called multiple times when data needs to be extracted from the
	/// runner. So this function should be lightweight and quick to run. Any
	/// heavy initialization should be done in the
	/// [`initialize`][RunnerExecutor::initialize] function.
	fn new(
		settings: &RunnerSettings<Self::Settings>,
		state: Self::InitializedState,
	) -> impl Future<Output = Self> + Send;

	/// This function is called when a deployment is created, or updated.
	/// The runner should return an error if the deployment failed to start.
	/// This will be used to retry the deployment.
	fn upsert_deployment(
		&self,
		deployment: WithId<Deployment>,
		running_details: DeploymentRunningDetails,
	) -> impl Future<Output = Result<(), RunnerError>> + Send;

	/// This function is called when a deployment is deleted. The runner should
	/// tear down the workload **and reclaim its persistent storage** — this is
	/// irreversible. To tear down a deployment that will be started again,
	/// use [`stop_deployment`](Self::stop_deployment) instead.
	///
	/// The runner should return an error if the deployment failed to delete.
	/// This will be used to retry the deletion.
	fn delete_deployment(
		&self,
		deployment_id: Uuid,
	) -> impl Future<Output = Result<(), RunnerError>> + Send;

	/// This function is called when a deployment is stopped. The runner should
	/// tear down the workload but keep its persistent storage, so the
	/// deployment can be started again later with its data intact.
	///
	/// Defaults to [`delete_deployment`](Self::delete_deployment), which is
	/// correct for a runner with no persistent storage. Runners that own
	/// storage must override it.
	fn stop_deployment(
		&self,
		deployment_id: Uuid,
	) -> impl Future<Output = Result<(), RunnerError>> + Send {
		self.delete_deployment(deployment_id)
	}

	/// This function should return a stream of all the running deployment IDs
	/// in the runner, sorted by the deployment ID.
	fn list_running_deployments<'a>(
		&self,
	) -> impl Future<Output = impl Stream<Item = Uuid> + 'a> + Send;

	/// This function should return the status of the deployment. This function
	/// will be called when the runner is reconciling the deployments to get the
	/// status of the deployment.
	fn get_deployment_status(
		&self,
		deployment_id: Uuid,
	) -> impl Future<Output = Result<LocalDeploymentStatus, RunnerError>> + Send;

	/// This function listens for changes to the deployment status and returns
	/// the new status when it's updated. This can be used to watch for status
	/// changes without polling.
	fn next_deployment_status(
		&self,
		deployment_id: Uuid,
	) -> impl Future<Output = Result<LocalDeploymentStatus, RunnerError>> + Send;

	/// Create or update a managed URL on the runner. The `host` is already
	/// resolved to a fully-qualified hostname (e.g. `myapp.example.com`) by the
	/// caller — the runner just writes the routing config.
	fn upsert_managed_url(
		&self,
		managed_url_id: Uuid,
		host: String,
		path: String,
		deployment_id: Uuid,
		port: u16,
	) -> impl Future<Output = Result<(), RunnerError>> + Send;

	/// Delete a managed URL from the runner.
	fn delete_managed_url(
		&self,
		managed_url_id: Uuid,
	) -> impl Future<Output = Result<(), RunnerError>> + Send;

	/// Returns all running managed URL IDs on the runner — used by the
	/// supervisor for reconciliation.
	fn list_running_managed_urls(
		&self,
	) -> impl Future<Output = Result<Vec<Uuid>, RunnerError>> + Send;
}
