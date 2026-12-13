use std::{
	collections::{BTreeMap, BTreeSet},
	fmt::{self, Display},
	str::FromStr,
};

use futures::StreamExt;
use models::api::workspace::deployment::*;
use serde::Serialize;
use sha2::{Digest as _, Sha256};
use tokio::{
	sync::mpsc,
	time::{self, Duration, Instant, MissedTickBehavior},
};
use tokio_util::sync::CancellationToken;

use super::{GLOBAL_CANCEL_TOKEN, db_helpers};
use crate::prelude::*;

/// One thing the controller reconciles on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
	/// The runner's own objects: the network, ingress, tunnel and Alloy. It
	/// sorts first, so it goes first among keys due together.
	System,
	/// A deployment: its workload, configs and volumes.
	Deployment(Uuid),
}

impl Display for Key {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::System => write!(f, "system"),
			Self::Deployment(id) => write!(f, "deployment/{id}"),
		}
	}
}

impl FromStr for Key {
	type Err = RunnerError;

	fn from_str(s: &str) -> Result<Self, Self::Err> {
		match s.split_once('/') {
			None if s == "system" => Some(Self::System),
			Some(("deployment", id)) => id.parse().map(Self::Deployment).ok(),
			_ => None,
		}
		.ok_or_else(|| RunnerError::host(format!("invalid owner `{s}`")))
	}
}

/// Reconciles each key on its own, whenever something names it and on every
/// sweep, until the exit signal. It returns an error only when the database
/// or the backend keeps failing.
///
/// Me: Docker can we have a kubernetes-like controller.
/// Docker: We have a kubernetes-like controller at home.
/// Controller at home:
#[instrument(skip_all)]
pub async fn run<E>(
	config: RunnerSettings<E::Settings>,
	mut executor: E,
	database: sqlx::Pool<DatabaseType>,
	mut reconcile_receiver: mpsc::UnboundedReceiver<Key>,
	status_sender: mpsc::UnboundedSender<(Uuid, ObservedDeploymentStatus)>,
) -> Result<!, RunnerError>
where
	E: RunnerExecutor + Send + Sync + 'static,
{
	// When each queued key is due. A key is in here at most once, so a burst of
	// events for one deployment is one reconcile.
	let mut due = BTreeMap::<Key, Instant>::new();

	// How many times each key's reconcile has failed consecutively.
	let mut failures = BTreeMap::<Key, u32>::new();

	let mut sweep = time::interval(constants::CONTROLLER_SWEEP_INTERVAL);
	sweep.set_missed_tick_behavior(MissedTickBehavior::Delay);

	// How many sweeps in a row have failed to list what to reconcile.
	let mut failed_sweeps = 0u32;
	let mut events = std::pin::pin!(executor.watch());

	loop {
		// The earliest queued key, and how long until it is due. With nothing
		// queued, it is the runner's own objects after a wait that never ends:
		// `sleep` caps `Duration::MAX` at about 30 years.
		let (key, wait) = due
			.iter()
			.min_by_key(|(_, at)| **at)
			.map(|(key, at)| (*key, at.saturating_duration_since(Instant::now())))
			.unwrap_or((Key::System, Duration::MAX));

		tokio::select! {
			// Aight I'mma head out
			() = GLOBAL_CANCEL_TOKEN.get_or_init(CancellationToken::new).cancelled() => {
				return Err(RunnerError::ExitSignalReceived);
			}
			// Reconcile this resource now. And when I say now, I mean eventually.
			key = reconcile_receiver.recv() => {
				// The channel closes only when the WebSocket loop has ended.
				let Some(key) = key else {
					return Err(RunnerError::host("the WebSocket loop's channel closed"));
				};
				// What upstream wants of it changed, so its backoff starts
				// over.
				failures.remove(&key);
				let at = Instant::now() + constants::CONTROLLER_DEBOUNCE;
				due.entry(key).and_modify(|due| *due = (*due).min(at)).or_insert(at);
			}
			// Docker said something about this resource changed. But won't handle
			// it on it's own. Docker is like the IRS in that sense. You figure
			// it out, and if you're wrong, you're in trouble.
			key = events.next() => {
				// The stream ends only after it has failed to reconnect
				// several times.
				let Some(key) = key else {
					// Docker said no more events for you. Quit and reconnect
					return Err(RunnerError::host("the backend's event stream ended"));
				};
				// A key that is backing off keeps its time: its own failed
				// apply may be what changed the backend.
				if !failures.contains_key(&key) {
					let at = Instant::now() + constants::CONTROLLER_DEBOUNCE;
					due.entry(key).and_modify(|due| *due = (*due).min(at)).or_insert(at);
				}
			}
			// You've gone far too long without checking on all deployments.
			_ = sweep.tick() => {
				// Every key there is: everything desired, everything the
				// backend holds, and the runner's own objects.
				let all = async {
					// All the deployments that the db think's it's supposed to be running
					let deployments = query!(
						r#"
						SELECT
							id
						FROM
							deployment;
						"#
					)
					.fetch_all(&database)
					.await?;

					// All the deployments that the backend is actually running.
					let held = executor.list().await?;

					Ok::<_, RunnerError>(
						deployments
							.into_iter()
							.map(|row| Key::Deployment(row.id))
							.chain(held)
							.chain([Key::System])
							.collect::<BTreeSet<_>>(),
					)
				}
				.await;

				match all {
					Ok(all) => {
						failed_sweeps = 0;
						let now = Instant::now();
						for key in all {
							// A key that is waiting or backing off keeps its
							// own time.
							due.entry(key).or_insert(now);
						}
					}
					Err(err) => {
						// Neither the database nor the backend should ever
						// fail to answer. Try again sooner, and give up after
						// enough failures in a row.
						failed_sweeps += 1;
						error!(%err, attempt = failed_sweeps, "Failed to list what to reconcile");
						if failed_sweeps >= constants::CONTROLLER_MAX_FAILED_SWEEPS {
							return Err(err);
						}
						if !matches!(err, RunnerError::DatabaseError(_)) {
							match E::initialize(&config).await {
								Ok(reconnected) => executor = reconnected,
								Err(err) => error!(%err, "Failed to reconnect to the backend"),
							}
						}
						sweep.reset_after(constants::CONTROLLER_INITIAL_BACKOFF * 2u32.pow(failed_sweeps));
					}
				}
			}
			() = time::sleep(wait) => {
				due.remove(&key);
				match reconcile(&executor, &config, &database, &status_sender, key).await {
					Ok(ReconcileOutcome::Done) => {
						failures.remove(&key);
					}
					Ok(ReconcileOutcome::RequeueAfter(after)) => {
						failures.remove(&key);
						due.insert(key, Instant::now() + after);
					}
					Err(err) => {
						let count = *failures
							.entry(key)
							.and_modify(|count| *count += 1)
							.or_insert(1);

						// The delay doubles with each failure in a row.
						let delay = constants::CONTROLLER_INITIAL_BACKOFF
							.saturating_mul(2u32.saturating_pow(count - 1))
							.min(constants::CONTROLLER_MAX_BACKOFF);

						warn!(?key, %err, count, ?delay, "Reconcile failed");
						// One failure can be a passing conflict, so a
						// deployment is reported only once it has failed
						// several times in a row.
						if let Key::Deployment(id) = key &&
							count >= constants::CONTROLLER_FAILURES_BEFORE_ERRORED
						{
							_ = status_sender.send((id, ObservedDeploymentStatus::Errored));
						}

						due.insert(key, Instant::now() + delay);
					}
				}
			}
		}
	}
}

/// Brings what the backend has of `key` to what the database wants of it. This
/// is the only place that decides what to do.
pub async fn reconcile<E>(
	executor: &E,
	config: &RunnerSettings<E::Settings>,
	database: &sqlx::Pool<DatabaseType>,
	status_sender: &mpsc::UnboundedSender<(Uuid, ObservedDeploymentStatus)>,
	key: Key,
) -> Result<ReconcileOutcome, RunnerError>
where
	E: RunnerExecutor + Send + Sync + 'static,
{
	match key {
		Key::Deployment(id) => {
			reconcile_deployment(executor, config, database, status_sender, id).await
		}
		Key::System => {
			// Every route the ingress serves: each deployment's default URL
			// on each of its HTTP ports, and every managed URL.
			let default_urls = query!(
				r#"
				SELECT
					deployment.id,
					deployment.should_run,
					deployment_exposed_port.port
				FROM
					deployment
				INNER JOIN
					deployment_exposed_port
				ON
					deployment_exposed_port.deployment_id = deployment.id
				WHERE
					deployment.deleted IS NULL
				ORDER BY
					deployment.id,
					deployment_exposed_port.port;
				"#
			)
			.fetch_all(database)
			.await?;
			let managed_urls = query!(
				r#"
				SELECT
					managed_url.host,
					managed_url.path,
					managed_url.deployment_id,
					managed_url.port,
					deployment.should_run
				FROM
					managed_url
				INNER JOIN
					deployment
				ON
					deployment.id = managed_url.deployment_id
				WHERE
					deployment.deleted IS NULL
				ORDER BY
					managed_url.id;
				"#
			)
			.fetch_all(database)
			.await?;

			let routes = default_urls
				.into_iter()
				.map(|row| Route {
					host: RouteHost::Default,
					path: String::from("/"),
					deployment_id: row.id,
					port: row.port,
					should_run: row.should_run,
				})
				.chain(managed_urls.into_iter().map(|row| Route {
					host: RouteHost::Managed(row.host),
					path: row.path,
					deployment_id: row.deployment_id,
					port: row.port,
					should_run: row.should_run,
				}))
				.collect::<Vec<_>>();

			executor.reconcile_system(&routes).await
		}
	}
}

/// Brings what the backend has of a deployment to what the database wants of
/// it: applied with its current spec, or gone.
async fn reconcile_deployment<E>(
	executor: &E,
	config: &RunnerSettings<E::Settings>,
	database: &sqlx::Pool<DatabaseType>,
	status_sender: &mpsc::UnboundedSender<(Uuid, ObservedDeploymentStatus)>,
	id: Uuid,
) -> Result<ReconcileOutcome, RunnerError>
where
	E: RunnerExecutor + Send + Sync + 'static,
{
	let observed = executor.observe_deployment(id).await?;

	let desired = match db_helpers::get_local_deployment_info(database, id).await {
		Ok(desired) => Some(desired),
		Err(RunnerError::UpstreamServerError(ErrorType::ResourceDoesNotExist)) => None,
		Err(err) => return Err(err),
	};

	match desired {
		// Not wanted here: it has no row, or is marked as deleted. Whatever the
		// backend holds of it goes, and then its rows.
		None => {
			if observed.is_some() {
				// Deleting takes the volumes with it, so the API has to agree the
				// deployment is gone from this runner.
				match client::make_request(
					ApiRequest::<GetDeploymentInfoRequest>::builder()
						.path(GetDeploymentInfoPath {
							workspace_id: config.workspace_id,
							deployment_id: id,
						})
						.query(())
						.headers(GetDeploymentInfoRequestHeaders {
							authorization: config.api_token.clone(),
							user_agent: config.user_agent.clone(),
						})
						.body(GetDeploymentInfoRequest)
						.build(),
				)
				.await
				{
					Ok(response) if response.body.deployment.runner == config.runner_id => {
						// The local state is wrong, and the next resync corrects it.
						warn!(deployment_id = %id, "Not deleting a deployment the API still has on this runner");
						return Ok(ReconcileOutcome::RequeueAfter(
							constants::CONTROLLER_UNCONFIRMED_DELETE_RECHECK,
						));
					}
					// Moved to another runner
					Ok(_) => {}
					// Deleted
					Err(err)
						if matches!(
							err.body.error,
							ErrorType::Unauthorized | ErrorType::ResourceDoesNotExist
						) => {}
					Err(err) => return Err(RunnerError::UpstreamServerError(err.body.error)),
				}

				info!(deployment_id = %id, "Deleting deployment");
				if let requeue @ ReconcileOutcome::RequeueAfter(_) =
					executor.delete_deployment(id).await?
				{
					return Ok(requeue);
				}
			}

			let mut transaction = database.begin().await?;
			// Only if it is still marked as deleted: a message or a resync may
			// have brought it back while the backend was being cleaned.
			db_helpers::delete_deployment_in_database(&mut transaction, id).await?;
			transaction.commit().await?;

			Ok(ReconcileOutcome::Done)
		}
		// Wanted here, running or stopped
		Some((deployment, running_details)) => {
			let secrets = db_helpers::get_local_secret_versions(database, id).await?;
			let spec_hash = spec_hash(&(
				&deployment,
				&running_details,
				&secrets,
				&config.data,
				constants::SPEC_VERSION,
			))?;

			match observed {
				// In sync: nothing to apply, so report what it is
				Some(running)
					if running.applied_spec == AppliedSpec::Complete(spec_hash.clone()) =>
				{
					_ = status_sender.send((id, running.status));
					Ok(match running.status {
						// The backend may report nothing when a workload fails
						// to start, so one that is still deploying is looked at
						// again soon.
						ObservedDeploymentStatus::Deploying => {
							ReconcileOutcome::RequeueAfter(constants::CONTROLLER_DEPLOYING_RECHECK)
						}
						_ => ReconcileOutcome::Done,
					})
				}
				// Out of sync, or not there: apply it, and come back to see what
				// it became
				_ => {
					info!(deployment_id = %id, "Applying deployment");
					let should_run = deployment.should_run;
					let applied = executor
						.upsert_deployment(WithId::new(id, deployment), running_details, &spec_hash)
						.await?;

					// Nothing has observed the new spec yet, so one that should run is
					// reported as deploying. One that shouldn't is left alone: the API
					// is already showing `stopping` on its own until it is observed
					// stopped, and reporting `deploying` for one that was already stopped
					// would briefly blip it if it's already stopped.
					//
					// For example: a secret is rotated while a deployment is stopped.
					// Its spec changed, so it is applied again, at zero replicas. If
					// that reported `deploying`, the API would show `stopping` even
					// thought it was just showing `stopped` for a few seconds, until
					// it is observed stopped again, though nothing was running.
					if should_run {
						_ = status_sender.send((id, ObservedDeploymentStatus::Deploying));
					}

					Ok(ReconcileOutcome::RequeueAfter(match applied {
						// The backend asked to come back itself
						ReconcileOutcome::RequeueAfter(after) => after,
						// The upsert says it's done, but we need to observe again. Requeue this for
						// observation
						ReconcileOutcome::Done => constants::CONTROLLER_DEPLOYING_RECHECK,
					}))
				}
			}
		}
	}
}

/// The hash of everything a spec is built from. The same inputs always hash
/// the same, so a difference means the spec has to be applied again.
pub fn spec_hash(inputs: &impl Serialize) -> Result<String, RunnerError> {
	Ok(
		Sha256::digest(serde_json::to_vec(inputs).map_err(RunnerError::host)?)
			.iter()
			.map(|byte| format!("{byte:02x}"))
			.collect(),
	)
}
