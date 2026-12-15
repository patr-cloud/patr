use std::{collections::BTreeSet, future::Future, time::Duration};

use futures::Stream;
use models::api::workspace::{deployment::*, runner::RunnerExposureType};
use serde::{Serialize, de::DeserializeOwned};

use crate::prelude::*;

/// How a reconcile, or a step of one, ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconcileOutcome {
	/// There is nothing left to do.
	Done,
	/// Something isn't ready yet. The same key is reconciled again after this
	/// long.
	RequeueAfter(Duration),
}

/// How far the backend is with applying a deployment's spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppliedSpec {
	/// The spec with this hash is fully applied: everything it needs is
	/// there, and nothing is left over from an earlier one.
	Complete(String),
	/// No spec is fully applied. It was never applied, an apply was cut short,
	/// or something of an earlier spec is still there. Applying it again is
	/// what finishes it.
	Incomplete,
}

/// What the backend has of a deployment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservedDeployment {
	/// The spec that is applied to it.
	pub applied_spec: AppliedSpec,
	/// The status it is in.
	pub status: ObservedDeploymentStatus,
}

/// The host a [`Route`] is served on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum RouteHost {
	/// The deployment's default URL, which the backend names itself.
	Default,
	/// A managed URL's host.
	Managed(String),
}

/// One thing the ingress serves: a host and path, and the deployment port it
/// leads to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Route {
	/// The host it is served on.
	pub host: RouteHost,
	/// The path it is mounted at.
	pub path: String,
	/// The deployment it leads to.
	pub deployment_id: Uuid,
	/// The deployment's port it leads to.
	pub port: u16,
	/// Whether that deployment should run. A route to one that shouldn't
	/// answers with the "deployment stopped" page.
	pub should_run: bool,
}

/// This trait is the main trait that the runner needs to implement to run the
/// resources.
pub trait RunnerExecutor: Sized {
	/// The settings type for the runner. This is used to store any additional
	/// settings needed for the runner.
	type Settings: Serialize + DeserializeOwned + Clone + Send + Sync + 'static;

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

	/// Connects to the backend. This is called when the runner starts, and
	/// again whenever the controller needs to reconnect.
	fn initialize(
		settings: &RunnerSettings<Self::Settings>,
	) -> impl Future<Output = Result<Self, RunnerError>> + Send;

	/// The keys of everything the backend holds for Patr. The sweep uses it to
	/// find what no row owns.
	fn list(&self) -> impl Future<Output = Result<BTreeSet<Key>, RunnerError>> + Send;

	/// What the backend has of a deployment, or `None` if it has nothing.
	fn observe_deployment(
		&self,
		deployment_id: Uuid,
	) -> impl Future<Output = Result<Option<ObservedDeployment>, RunnerError>> + Send;

	/// Applies a deployment, and records `spec_hash` on it once it is applied.
	/// A deployment that shouldn't run is applied too: no workload, its
	/// storage kept.
	///
	/// Nothing calls this again for a
	/// [`RequeueAfter`][ReconcileOutcome::RequeueAfter]: the deployment is
	/// reconciled again, and this is only called if
	/// [`observe_deployment`][RunnerExecutor::observe_deployment] doesn't
	/// report `spec_hash` as [`Complete`][AppliedSpec::Complete] for it. So a
	/// backend that returns one, with work left to do, must report
	/// [`Incomplete`][AppliedSpec::Incomplete] until that work is done.
	fn upsert_deployment(
		&self,
		deployment: WithId<Deployment>,
		running_details: DeploymentRunningDetails,
		spec_hash: &str,
	) -> impl Future<Output = Result<ReconcileOutcome, RunnerError>> + Send;

	/// Removes everything of a deployment, its storage included. This is
	/// irreversible.
	fn delete_deployment(
		&self,
		deployment_id: Uuid,
	) -> impl Future<Output = Result<ReconcileOutcome, RunnerError>> + Send;

	/// Brings the runner's own objects up to date, serving exactly these
	/// routes.
	fn reconcile_system(
		&self,
		routes: &[Route],
	) -> impl Future<Output = Result<ReconcileOutcome, RunnerError>> + Send;

	/// Stores the tunnel token, and returns whether it changed.
	fn update_ingress_token(
		&self,
		token: String,
	) -> impl Future<Output = Result<bool, RunnerError>> + Send;

	/// The keys whose backend state changed. The stream doesn't borrow the
	/// executor. It reconnects on its own, and ends only once it has failed to
	/// several times in a row.
	fn watch(&self) -> impl Stream<Item = Key> + Send + use<Self>;
}
