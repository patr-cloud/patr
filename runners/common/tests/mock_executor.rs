use std::{
	collections::{BTreeMap, BTreeSet, VecDeque},
	sync::{Arc, Mutex},
	time::Duration,
};

use common::prelude::*;
use futures::{Stream, stream};
use models::api::workspace::deployment::*;
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

/// Record of a single executor call, used for assertions in tests.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExecutorCall {
	Initialize,
	List,
	Observe(Uuid),
	Upsert(Uuid),
	Delete(Uuid),
	ReconcileSystem,
	UpdateIngressToken,
}

/// What a scripted call does instead of succeeding.
#[derive(Debug, Clone, Copy)]
pub enum Outcome {
	/// The call returns an error.
	Fail,
	/// The call returns `ReconcileOutcome::RequeueAfter` with this wait.
	Pending(Duration),
}

/// What the mock backend holds of a deployment.
#[derive(Debug, Clone)]
pub struct MockDeployment {
	/// The hash it was last applied with. `None` for one that was never fully
	/// applied.
	pub spec_hash: Option<String>,
	/// Whether it was applied as running.
	pub should_run: bool,
}

/// The mock runner's own settings. They are part of every spec hash.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MockSettings {
	pub region: String,
}

/// Every mock backend in this process, by runner ID. `MockExecutor::initialize`
/// only gets the settings, and it has to connect to the same backend every
/// time it is called for a runner, as a real executor does.
static BACKENDS: Mutex<BTreeMap<Uuid, Arc<MockExecutorState>>> = Mutex::new(BTreeMap::new());

/// The mock backend, shared by every `MockExecutor` of a runner.
///
/// - `calls`: append-only log of every call, in order.
/// - `held`: the deployments the backend holds something of.
/// - `statuses`: what `observe_deployment()` reports per deployment. Without one, a deployment
///   reads `Running` if it was applied as running, and `Stopped` if not.
/// - `script`: what the next calls do instead of succeeding, per call.
/// - `routes`: every route table handed to `reconcile_system()`, in order.
/// - `ingress_token`: the tunnel token that was stored last.
/// - `watchers`: the senders behind each `watch()` stream. Clearing them ends the streams.
/// - `delete_gate`: when set, the next `delete_deployment()` says it has started on the first
///   channel, and waits on the second before it goes on.
#[derive(Default)]
pub struct MockExecutorState {
	pub calls: Mutex<Vec<ExecutorCall>>,
	pub held: Mutex<BTreeMap<Uuid, MockDeployment>>,
	pub statuses: Mutex<BTreeMap<Uuid, ObservedDeploymentStatus>>,
	pub script: Mutex<BTreeMap<ExecutorCall, VecDeque<Outcome>>>,
	pub routes: Mutex<Vec<Vec<Route>>>,
	pub ingress_token: Mutex<Option<String>>,
	pub watchers: Mutex<Vec<mpsc::UnboundedSender<Key>>>,
	pub delete_gate: Mutex<Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>>,
}

impl MockExecutorState {
	/// The backend of a runner, created the first time it is asked for.
	pub fn of(runner_id: Uuid) -> Arc<Self> {
		BACKENDS
			.lock()
			.unwrap()
			.entry(runner_id)
			.or_default()
			.clone()
	}

	/// Makes the next calls of `call` end with `outcomes`, in order, instead
	/// of succeeding.
	pub fn script(&self, call: ExecutorCall, outcomes: impl IntoIterator<Item = Outcome>) {
		self.script
			.lock()
			.unwrap()
			.entry(call)
			.or_default()
			.extend(outcomes);
	}

	/// Makes the backend hold a deployment that was never applied with a spec
	/// hash, like one that no row owns.
	pub fn hold(&self, deployment_id: Uuid) {
		self.held.lock().unwrap().insert(
			deployment_id,
			MockDeployment {
				spec_hash: None,
				should_run: true,
			},
		);
	}

	/// Reports an event for `key` on every `watch()` stream, as a backend
	/// does when one of its objects changes.
	pub fn emit(&self, key: Key) {
		self.watchers
			.lock()
			.unwrap()
			.retain(|watcher| watcher.send(key).is_ok());
	}

	pub fn call_count(&self, predicate: impl Fn(&ExecutorCall) -> bool) -> usize {
		self.calls
			.lock()
			.unwrap()
			.iter()
			.filter(|c| predicate(c))
			.count()
	}

	pub fn has_call(&self, predicate: impl Fn(&ExecutorCall) -> bool) -> bool {
		self.call_count(predicate) > 0
	}

	/// What the backend holds of a deployment, if anything.
	pub fn held(&self, deployment_id: Uuid) -> Option<MockDeployment> {
		self.held.lock().unwrap().get(&deployment_id).cloned()
	}

	/// The route table `reconcile_system()` was last handed.
	pub fn last_routes(&self) -> Option<Vec<Route>> {
		self.routes.lock().unwrap().last().cloned()
	}

	/// Records a call, and returns what the script says it does instead of
	/// succeeding.
	fn record(&self, call: ExecutorCall) -> Option<Outcome> {
		self.calls.lock().unwrap().push(call.clone());
		self.script
			.lock()
			.unwrap()
			.get_mut(&call)
			.and_then(VecDeque::pop_front)
	}
}

/// An executor over an in-memory backend. Applying a deployment makes the
/// backend hold it with the spec hash it was applied with, and deleting it
/// removes it.
#[derive(Clone)]
pub struct MockExecutor {
	pub state: Arc<MockExecutorState>,
}

impl RunnerExecutor for MockExecutor {
	type Settings = MockSettings;

	fn runner_exposure_type(_: &RunnerSettings<Self::Settings>) -> RunnerExposureType {
		RunnerExposureType::Private
	}

	async fn initialize(settings: &RunnerSettings<Self::Settings>) -> Result<Self, RunnerError> {
		let state = MockExecutorState::of(settings.runner_id);
		if state.record(ExecutorCall::Initialize).is_some() {
			return Err(RunnerError::host("failed to connect to the backend"));
		}
		Ok(Self { state })
	}

	async fn list(&self) -> Result<BTreeSet<Key>, RunnerError> {
		if self.state.record(ExecutorCall::List).is_some() {
			return Err(RunnerError::host("failed to list"));
		}
		Ok(self
			.state
			.held
			.lock()
			.unwrap()
			.keys()
			.map(|id| Key::Deployment(*id))
			.collect())
	}

	async fn observe_deployment(
		&self,
		deployment_id: Uuid,
	) -> Result<Option<ObservedDeployment>, RunnerError> {
		if self
			.state
			.record(ExecutorCall::Observe(deployment_id))
			.is_some()
		{
			return Err(RunnerError::host("failed to observe"));
		}
		let Some(held) = self.state.held(deployment_id) else {
			return Ok(None);
		};
		let status = self
			.state
			.statuses
			.lock()
			.unwrap()
			.get(&deployment_id)
			.copied()
			.unwrap_or(
				if held.should_run {
					ObservedDeploymentStatus::Running
				} else {
					ObservedDeploymentStatus::Stopped
				},
			);
		Ok(Some(ObservedDeployment {
			applied_spec: held
				.spec_hash
				.map_or(AppliedSpec::Incomplete, AppliedSpec::Complete),
			status,
		}))
	}

	async fn upsert_deployment(
		&self,
		deployment: WithId<Deployment>,
		_running_details: DeploymentRunningDetails,
		spec_hash: &str,
	) -> Result<ReconcileOutcome, RunnerError> {
		let outcome = self.state.record(ExecutorCall::Upsert(deployment.id));
		if let Some(Outcome::Fail) = outcome {
			return Err(RunnerError::host("failed to upsert"));
		}
		// A real executor is only ever pending after the hash is written: all
		// that is left by then is cleaning up.
		self.state.held.lock().unwrap().insert(
			deployment.id,
			MockDeployment {
				spec_hash: Some(String::from(spec_hash)),
				should_run: deployment.should_run,
			},
		);
		Ok(match outcome {
			Some(Outcome::Pending(after)) => ReconcileOutcome::RequeueAfter(after),
			_ => ReconcileOutcome::Done,
		})
	}

	async fn delete_deployment(
		&self,
		deployment_id: Uuid,
	) -> Result<ReconcileOutcome, RunnerError> {
		let gate = self.state.delete_gate.lock().unwrap().take();
		if let Some((started, release)) = gate {
			_ = started.send(());
			_ = release.await;
		}
		match self.state.record(ExecutorCall::Delete(deployment_id)) {
			Some(Outcome::Fail) => Err(RunnerError::host("failed to delete")),
			Some(Outcome::Pending(after)) => Ok(ReconcileOutcome::RequeueAfter(after)),
			None => {
				self.state.held.lock().unwrap().remove(&deployment_id);
				Ok(ReconcileOutcome::Done)
			}
		}
	}

	async fn reconcile_system(&self, routes: &[Route]) -> Result<ReconcileOutcome, RunnerError> {
		match self.state.record(ExecutorCall::ReconcileSystem) {
			Some(Outcome::Fail) => Err(RunnerError::host("failed to reconcile the system")),
			Some(Outcome::Pending(after)) => Ok(ReconcileOutcome::RequeueAfter(after)),
			None => {
				self.state.routes.lock().unwrap().push(routes.to_vec());
				Ok(ReconcileOutcome::Done)
			}
		}
	}

	async fn update_ingress_token(&self, token: String) -> Result<bool, RunnerError> {
		self.state.record(ExecutorCall::UpdateIngressToken);
		let mut stored = self.state.ingress_token.lock().unwrap();
		let changed = stored.as_ref() != Some(&token);
		*stored = Some(token);
		Ok(changed)
	}

	fn watch(&self) -> impl Stream<Item = Key> + Send + use<> {
		let (sender, receiver) = mpsc::unbounded_channel();
		self.state.watchers.lock().unwrap().push(sender);
		stream::unfold(receiver, async |mut receiver| {
			receiver.recv().await.map(|key| (key, receiver))
		})
	}
}
