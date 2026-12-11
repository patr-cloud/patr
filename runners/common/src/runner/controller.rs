use std::{
	collections::{BTreeMap, BTreeSet},
	fmt::Display,
	pin::Pin,
	task::{Context, Poll, ready},
};

use ::time::OffsetDateTime;
use futures::{Stream, StreamExt};
use models::api::workspace::deployment::*;
use sha2::{Digest as _, Sha256};
use tokio::{
	sync::mpsc,
	time::{self, Duration, Instant, Sleep},
};

use super::{db_helpers, websocket::WebSocketMessage};
use crate::prelude::*;

/// Bumped whenever how objects are applied changes, so every object's hash
/// changes and every object is applied again.
pub const SPEC_VERSION: u32 = 1;

/// How long one reconcile can take before it counts as failed, so a call that
/// hangs can't hold up every other owner.
const RECONCILE_TIMEOUT: Duration = Duration::from_secs(60);

/// Initial delay before retrying an owner whose objects failed to apply.
const INITIAL_RETRY_BACKOFF: Duration = Duration::from_secs(1);

/// Maximum delay between retries of an owner whose objects fail to apply.
const MAX_RETRY_BACKOFF: Duration = Duration::from_secs(5 * 60);

/// How soon a deployment whose status is still settling is observed again:
/// while it deploys, since the backend may report nothing when it fails to,
/// or after observing it failed.
const OBSERVE_RECHECK: Duration = Duration::from_secs(5);

/// How soon an owner with objects waiting to be deleted is reconciled again.
const WAITING_RECHECK: Duration = Duration::from_secs(30);

/// Returns how long an owner goes between reconciles when nothing else wakes
/// it, so nothing is lost if a change is missed. 10 seconds in debug, 10
/// minutes in release.
fn reconcile_interval() -> Duration {
	if cfg!(debug_assertions) {
		Duration::from_secs(10)
	} else {
		Duration::from_secs(60 * 10)
	}
}

/// What reconciling one owner did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Outcome {
	/// An object failed to apply, or was blocked by a dependency that did. The
	/// owner is retried with backoff.
	pub failed: bool,
	/// An object couldn't be deleted yet: it's still in use, a finalizer
	/// hasn't finished, or deleting it failed. A later reconcile tries again.
	pub waiting: bool,
	/// An object was applied or deleted.
	pub changed: bool,
	/// Nothing is expected and nothing is left, so the owner isn't reconciled
	/// again until something names it.
	pub gone: bool,
}

/// When each owner is reconciled next. One sleep covers them all, set to the
/// earliest deadline.
struct Wakeups {
	/// When each owner is due.
	deadlines: BTreeMap<Owner, Instant>,
	/// Sleeps until the earliest deadline.
	sleep: Pin<Box<Sleep>>,
}

impl Wakeups {
	/// Wakes `owner` after `delay`, unless it's already due sooner.
	fn schedule(&mut self, owner: Owner, delay: Duration) {
		let deadline = Instant::now() + delay;
		self.deadlines
			.entry(owner)
			.and_modify(|due| *due = (*due).min(deadline))
			.or_insert(deadline);
	}
}

impl Stream for Wakeups {
	type Item = Owner;

	fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
		loop {
			// Nothing to wake. Only the controller's loop schedules wakeups, and
			// it polls this again right after, so this never ends. Owners due at
			// the same time go in order, `System` first
			let Some((&owner, &due)) = self
				.deadlines
				.iter()
				.min_by_key(|&(owner, due)| (*due, *owner))
			else {
				return Poll::Pending;
			};
			if due <= Instant::now() {
				self.deadlines.remove(&owner);
				return Poll::Ready(Some(owner));
			}
			if self.sleep.deadline() != due {
				self.sleep.as_mut().reset(due);
			}
			ready!(self.sleep.as_mut().poll(cx));
		}
	}
}

/// Reconciles owners until the runner exits, one at a time: makes the objects
/// on the backend match what the local state expects, and records each
/// deployment's observed status after its reconcile. An owner is reconciled
/// when an upstream change or the backend's events name it, when its retry or
/// recheck is due, and otherwise every [`reconcile_interval`].
///
/// It reaps every object the local state doesn't expect, so it must never start
/// on a freshly created database before a resync has filled it.
pub async fn run<E: RunnerExecutor>(
	mut receiver: mpsc::UnboundedReceiver<Owner>,
	websocket_tx: mpsc::UnboundedSender<WebSocketMessage>,
	executor: E,
	config: RunnerSettings<E::Settings>,
	database: sqlx::Pool<DatabaseType>,
) -> Result<!, RunnerError> {
	// A finalizer still marked running was interrupted, since the reconciles
	// that run them stop with the runner.
	if let Err(err) = query!(
		r#"
		UPDATE
			object_finalizer
		SET
			state = 'pending'
		WHERE
			state = 'running';
		"#
	)
	.execute(&database)
	.await
	{
		error!(?err, "Failed to reset interrupted finalizers");
	}

	// The current retry delay of each owner whose objects failed to apply.
	let mut backoff = BTreeMap::<Owner, Duration>::new();
	// Every owner is due straight away, including the ones only the backend
	// has objects for, so their objects are reaped.
	let mut wakeups = Wakeups {
		deadlines: BTreeMap::new(),
		sleep: Box::pin(time::sleep(Duration::ZERO)),
	};
	for owner in all_owners(&executor, &database).await {
		wakeups.schedule(owner, Duration::ZERO);
	}
	// The backend's events. The stream reconnects on its own, and an event it
	// misses anyway is caught by the owner's next reconcile.
	let mut watch = Box::pin(executor.watch().fuse());

	loop {
		let owner = async {
			loop {
				tokio::select! {
					biased;
					// What it expects changed, so it's reconciled now, even if
					// it's waiting for a retry
					Some(owner) = receiver.recv() => {
						backoff.remove(&owner);
						wakeups.schedule(owner, Duration::ZERO);
					}
					// An owner waiting for a retry reads `Errored` until then,
					// whatever the backend says
					Some(owner) = watch.next() => {
						if !backoff.contains_key(&owner) {
							wakeups.schedule(owner, Duration::ZERO);
						}
					}
					Some(owner) = wakeups.next() => break owner,
				}
			}
		}
		.with_cancel_check()
		.await?;

		let outcome = time::timeout(
			RECONCILE_TIMEOUT,
			reconcile(&executor, &config, &database, owner),
		)
		.with_cancel_check()
		.await?
		.unwrap_or_else(|_| Err(RunnerError::host("the reconcile timed out")))
		.unwrap_or_else(|err| {
			error!(%owner, ?err, "Failed to reconcile");
			Outcome {
				failed: true,
				..Default::default()
			}
		});

		let recheck = match owner {
			Owner::Deployment(deployment_id) => {
				observe(
					&executor,
					&database,
					&websocket_tx,
					deployment_id,
					outcome.failed,
				)
				.with_cancel_check()
				.await?
			}
			Owner::System | Owner::ManagedUrl(_) => None,
		};

		// The ingress mounts other owners' routes, so it follows their changes
		if owner != Owner::System && outcome.changed {
			wakeups.schedule(Owner::System, Duration::ZERO);
		}

		if outcome.failed {
			let delay = backoff.get(&owner).map_or(INITIAL_RETRY_BACKOFF, |delay| {
				(*delay * 2).min(MAX_RETRY_BACKOFF)
			});
			backoff.insert(owner, delay);
			wakeups.schedule(owner, delay);
		} else {
			backoff.remove(&owner);
			let next = recheck
				.or_else(|| outcome.waiting.then_some(WAITING_RECHECK))
				.or_else(|| (!outcome.gone).then(reconcile_interval));
			if let Some(next) = next {
				wakeups.schedule(owner, next);
			}
		}
	}
}

/// Every owner: the runner itself, every deployment and managed URL in the
/// local state, and every owner objects exist for, so objects of owners that
/// are gone get reaped.
async fn all_owners<E: RunnerExecutor>(
	executor: &E,
	database: &sqlx::Pool<DatabaseType>,
) -> BTreeSet<Owner> {
	let mut owners = BTreeSet::from([Owner::System]);

	match db_helpers::load_local_state(database).await {
		Ok(local) => {
			owners.extend(local.deployments.keys().copied().map(Owner::Deployment));
			owners.extend(local.managed_urls.keys().copied().map(Owner::ManagedUrl));
		}
		Err(err) => error!(?err, "Failed to load the local state to reconcile"),
	}

	match executor.list(None).await {
		Ok(objects) => owners.extend(objects.into_iter().map(|object| object.owner)),
		Err(err) => error!(?err, "Failed to list objects to reconcile"),
	}

	owners
}

/// Reconciles one owner. Applies every expected object that's missing or out
/// of date, dependencies first, skipping objects whose dependencies failed.
/// Then deletes every object that's no longer expected, dependents first,
/// leaving objects that are still in use or whose finalizers haven't finished.
pub async fn reconcile<E: RunnerExecutor>(
	executor: &E,
	config: &RunnerSettings<E::Settings>,
	database: &sqlx::Pool<DatabaseType>,
	owner: Owner,
) -> Result<Outcome, RunnerError> {
	let local = db_helpers::load_local_state(database).await?;
	let inputs = executor.inputs(owner).await?;
	let expected = executor.expected(owner, &local, &inputs)?;
	let actual = executor
		.list(Some(owner))
		.await?
		.into_iter()
		.map(|object| (object.id.clone(), object))
		.collect::<BTreeMap<_, _>>();

	let mut outcome = Outcome::default();

	// An object's hash covers its spec and its dependencies' hashes, so a
	// changed dependency re-applies everything that depends on it.
	let mut hashes = BTreeMap::<E::Id, String>::new();
	for id in expected.apply_order()? {
		let Some((spec, depends_on)) = expected.nodes.get(&id) else {
			continue;
		};

		let mut hasher = Sha256::new();
		hasher.update(SPEC_VERSION.to_be_bytes());
		hasher.update(serde_json::to_vec(spec).map_err(RunnerError::host)?);
		let mut blocked = false;
		for dependency in depends_on {
			let Some(dependency_hash) = hashes.get(dependency) else {
				blocked = true;
				break;
			};
			hasher.update(dependency.to_string());
			hasher.update(dependency_hash);
		}
		if blocked {
			outcome.failed = true;
			continue;
		}
		let hash = hasher
			.finalize()
			.iter()
			.map(|byte| format!("{byte:02x}"))
			.collect::<String>();

		if actual.get(&id).is_none_or(|object| object.hash != hash) {
			if let Err(err) = executor.apply(owner, &id, spec, &hash).await {
				warn!(%owner, %id, ?err, "Failed to apply object");
				outcome.failed = true;
				continue;
			}
			outcome.changed = true;
		}
		hashes.insert(id, hash);
	}

	let mut unexpected = ExpectedGraph::<E::Id, ()>::new(owner);
	for (id, object) in &actual {
		if expected.nodes.contains_key(id) {
			continue;
		}
		unexpected.add(
			id.clone(),
			(),
			object
				.depends_on
				.iter()
				.filter(|dependency| {
					actual.contains_key(*dependency) && !expected.nodes.contains_key(*dependency)
				})
				.cloned(),
		);
	}
	let mut reap_order = unexpected.apply_order()?;
	reap_order.reverse();

	for id in reap_order {
		match executor.in_use(&id).await {
			Ok(false) => {}
			Ok(true) => {
				outcome.waiting = true;
				continue;
			}
			Err(err) => {
				warn!(%owner, %id, ?err, "Failed to check whether an object is in use");
				outcome.waiting = true;
				continue;
			}
		}

		let finalizers = executor.finalizers(&id);
		if !finalizers.is_empty() {
			// An object with finalizers lives as long as its owner: a volume
			// a deployment no longer mounts keeps its data until the
			// deployment itself is gone.
			if !expected.nodes.is_empty() {
				continue;
			}

			let mut finalized = true;
			for finalizer in finalizers {
				match finalize(config, database, owner, &id, finalizer).await {
					Ok(done) => finalized &= done,
					Err(err) => {
						warn!(%owner, %id, %finalizer, ?err, "Failed to run finalizer");
						finalized = false;
					}
				}
			}
			if !finalized {
				outcome.waiting = true;
				continue;
			}
		}

		match executor.delete(&id).await {
			Ok(DeleteOutcome::Deleted) => {
				outcome.changed = true;
				query!(
					r#"
					DELETE FROM
						object_finalizer
					WHERE
						object_id = $1;
					"#,
					id.to_string()
				)
				.execute(database)
				.await?;
			}
			Ok(DeleteOutcome::InUse) => outcome.waiting = true,
			Err(err) => {
				warn!(%owner, %id, ?err, "Failed to delete object");
				outcome.waiting = true;
			}
		}
	}

	outcome.gone = expected.nodes.is_empty() && !outcome.waiting;
	Ok(outcome)
}

/// Records a deployment's observed status after its reconcile, and sends it
/// upstream if it changed: `Errored` if the reconcile failed, otherwise what
/// the backend reports. Returns how soon to observe it again, if its status is
/// still settling.
async fn observe<E: RunnerExecutor>(
	executor: &E,
	database: &sqlx::Pool<DatabaseType>,
	websocket_tx: &mpsc::UnboundedSender<WebSocketMessage>,
	deployment_id: Uuid,
	failed: bool,
) -> Option<Duration> {
	let status = if failed {
		ObservedDeploymentStatus::Errored
	} else {
		match executor.observe(deployment_id).await {
			Ok(status) => status,
			Err(err) => {
				warn!(%deployment_id, ?err, "Failed to observe deployment");
				return Some(OBSERVE_RECHECK);
			}
		}
	};

	match query!(
		r#"
		UPDATE
			deployment
		SET
			observed_status = $1
		WHERE
			id = $2 AND
			observed_status IS NOT $1;
		"#,
		status,
		deployment_id
	)
	.execute(database)
	.await
	{
		// Unchanged, or the deployment is gone
		Ok(result) if result.rows_affected() == 0 => {}
		Ok(_) => {
			let _ = websocket_tx.send(WebSocketMessage::SendStatusUpdate {
				resource_id: deployment_id,
				status,
			});
		}
		Err(err) => error!(%deployment_id, ?err, "Failed to record the observed status"),
	}

	(status == ObservedDeploymentStatus::Deploying).then_some(OBSERVE_RECHECK)
}

/// Runs one finalizer of an object, recording its progress in
/// `object_finalizer`. Returns whether it's done. A finalizer that's already
/// done isn't run again.
async fn finalize<S>(
	config: &RunnerSettings<S>,
	database: &sqlx::Pool<DatabaseType>,
	owner: Owner,
	object_id: &impl Display,
	finalizer: FinalizerKind,
) -> Result<bool, RunnerError> {
	let object_id = object_id.to_string();

	let state = query!(
		r#"
		SELECT
			state
		FROM
			object_finalizer
		WHERE
			object_id = $1 AND
			finalizer = $2;
		"#,
		object_id,
		finalizer.to_string()
	)
	.fetch_optional(database)
	.await?
	.map(|row| row.state);
	if state.as_deref() == Some("done") {
		return Ok(true);
	}

	let Owner::Deployment(deployment_id) = owner else {
		return Err(RunnerError::host(format!(
			"`{object_id}` has a {finalizer} finalizer, but `{owner}` isn't a deployment"
		)));
	};

	query!(
		r#"
		INSERT INTO
			object_finalizer(
				object_id,
				deployment_id,
				finalizer,
				state,
				attempts,
				last_error,
				last_updated
			)
		VALUES
			($1, $2, $3, 'running', 1, NULL, $4)
		ON CONFLICT(object_id, finalizer) DO UPDATE SET
			state = 'running',
			attempts = attempts + 1,
			last_updated = $4;
		"#,
		object_id,
		deployment_id,
		finalizer.to_string(),
		OffsetDateTime::now_utc()
	)
	.execute(database)
	.await?;

	let last_error = match finalizer {
		FinalizerKind::Volume => {
			let RunnerSettings {
				workspace_id,
				runner_id,
				api_token,
				user_agent,
				..
			} = config;

			// The API answers the same 401 for a deleted deployment as for
			// one the runner can't see, and both mean the volume's data
			// isn't needed here any more.
			match client::make_request(
				ApiRequest::<GetDeploymentInfoRequest>::builder()
					.path(GetDeploymentInfoPath {
						workspace_id: *workspace_id,
						deployment_id,
					})
					.query(())
					.headers(GetDeploymentInfoRequestHeaders {
						authorization: api_token.clone(),
						user_agent: user_agent.clone(),
					})
					.body(GetDeploymentInfoRequest)
					.build(),
			)
			.await
			{
				Ok(response) if response.body.deployment.runner != *runner_id => None,
				Ok(_) => Some("still_on_this_runner"),
				Err(err)
					if matches!(
						err.body.error,
						ErrorType::Unauthorized | ErrorType::ResourceDoesNotExist
					) =>
				{
					None
				}
				Err(_) => Some("api_unreachable"),
			}
		}
	};

	query!(
		r#"
		UPDATE
			object_finalizer
		SET
			state = $1,
			last_error = $2,
			last_updated = $3
		WHERE
			object_id = $4 AND
			finalizer = $5;
		"#,
		if last_error.is_none() {
			"done"
		} else {
			"failed"
		},
		last_error,
		OffsetDateTime::now_utc(),
		object_id,
		finalizer.to_string()
	)
	.execute(database)
	.await?;

	Ok(last_error.is_none())
}
