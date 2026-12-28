//! Everything that talks to the API: the WebSocket loop on its own, the
//! controller where it asks the API before it deletes, both of them wired
//! together, and the runner as a whole.
//!
//! These share the test server on port 3000, so they run one at a time.

use std::{
	collections::{BTreeMap, BTreeSet},
	sync::Arc,
};

use common::{
	db,
	runner::{controller, db_helpers, websocket},
};
use http::StatusCode;
use models::api::workspace::{
	managed_url::{ManagedUrl, ManagedUrlType},
	runner::StreamRunnerDataForWorkspaceServerMsg,
	secret::Secret,
};
use tokio::{
	sync::{mpsc, oneshot},
	task::JoinHandle,
};

use crate::{
	managed_server::{self, ManagedServerState},
	prelude::*,
};

/// The WebSocket loop running on a setup, with the controller's ends of its
/// channels in the test's hands.
struct WebSocket {
	/// The keys it queues for the controller.
	keys: mpsc::UnboundedReceiver<Key>,
	/// Sends a status, as the controller does.
	statuses: mpsc::UnboundedSender<(Uuid, ObservedDeploymentStatus)>,
	/// The loop itself, which only ends with an error.
	handle: JoinHandle<Result<!, RunnerError>>,
}

impl WebSocket {
	/// The next `count` keys it queues, having made sure that no more follow.
	async fn next_keys(&mut self, count: usize) -> Vec<Key> {
		let mut keys = Vec::new();
		for _ in 0..count {
			keys.push(
				tokio::time::timeout(Duration::from_secs(5), self.keys.recv())
					.await
					.unwrap_or_else(|_| panic!("only {keys:?} were queued"))
					.expect("the WebSocket loop stopped"),
			);
		}
		tokio::time::sleep(Duration::from_millis(300)).await;
		if let Ok(key) = self.keys.try_recv() {
			panic!("{key:?} was queued after {keys:?}");
		}
		keys
	}

	/// Every key it has queued since this, or `next_keys`, was last called.
	fn queued_keys(&mut self) -> Vec<Key> {
		let mut keys = Vec::new();
		while let Ok(key) = self.keys.try_recv() {
			keys.push(key);
		}
		keys
	}
}

/// A fresh database and backend for a runner the test server knows.
async fn managed() -> (Arc<ManagedServerState>, TestSetup) {
	let server = managed_server::get_managed_server().await;
	let setup = setup().await;
	server.register_runner(setup.config.runner_id);
	(server, setup)
}

/// Runs the WebSocket loop on a setup, without a controller.
fn spawn_websocket(setup: &TestSetup) -> WebSocket {
	let (keys_sender, keys_receiver) = mpsc::unbounded_channel();
	let (statuses_sender, statuses_receiver) = mpsc::unbounded_channel();
	let handle = tokio::spawn(websocket::run(
		setup.config.clone(),
		setup.executor.clone(),
		setup.database.clone(),
		keys_sender,
		statuses_receiver,
	));
	WebSocket {
		keys: keys_receiver,
		statuses: statuses_sender,
		handle,
	}
}

/// Runs both loops on a setup, wired to each other the way `Runner::run` wires
/// them.
fn spawn_runner(setup: &TestSetup) {
	let (keys_sender, keys_receiver) = mpsc::unbounded_channel();
	let (statuses_sender, statuses_receiver) = mpsc::unbounded_channel();
	tokio::spawn(websocket::run(
		setup.config.clone(),
		setup.executor.clone(),
		setup.database.clone(),
		keys_sender,
		statuses_receiver,
	));
	tokio::spawn(controller::run(
		setup.config.clone(),
		setup.executor.clone(),
		setup.database.clone(),
		keys_receiver,
		statuses_sender,
	));
}

/// When the database last completed a resync, as the resync records it.
async fn last_resync(database: &sqlx::Pool<DatabaseType>) -> Option<String> {
	sqlx::query("SELECT value FROM meta_data WHERE id = 'last_resync'")
		.fetch_optional(database)
		.await
		.unwrap()
		.map(|row| row.get("value"))
}

/// Waits for a resync to complete after the one at `previous`, and returns
/// when it did.
async fn next_resync(
	database: &sqlx::Pool<DatabaseType>,
	previous: Option<String>,
) -> Option<String> {
	wait_until(
		async || last_resync(database).await != previous,
		Duration::from_secs(15),
	)
	.await;
	// Its keys are queued right after it is recorded.
	tokio::time::sleep(Duration::from_millis(100)).await;
	last_resync(database).await
}

/// Whether `sql`, bound to `id`, returns a row.
async fn row_exists(database: &sqlx::Pool<DatabaseType>, sql: &str, id: Uuid) -> bool {
	sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
		.bind(id)
		.fetch_optional(database)
		.await
		.unwrap()
		.is_some()
}

/// Whether a deployment has a row that isn't marked as deleted.
async fn is_live(database: &sqlx::Pool<DatabaseType>, id: Uuid) -> bool {
	row_exists(
		database,
		"SELECT 1 FROM deployment WHERE id = $1 AND deleted IS NULL",
		id,
	)
	.await
}

/// How many times a deployment was applied.
fn upserts(setup: &TestSetup, id: Uuid) -> usize {
	setup
		.mock_state
		.call_count(|c| *c == ExecutorCall::Upsert(id))
}

/// A managed URL at `app.` of a domain, proxying to a deployment's port 80.
fn managed_url(deployment_id: Uuid, domain_id: Uuid) -> ManagedUrl {
	ManagedUrl {
		sub_domain: "app".to_string(),
		domain_id,
		path: "/".to_string(),
		url_type: ManagedUrlType::ProxyDeployment {
			deployment_id,
			port: 80,
		},
		is_active: true,
	}
}

/// A secret whose value last changed at `last_updated`.
fn secret(last_updated: time::OffsetDateTime) -> Secret {
	Secret {
		name: "API_KEY".to_string(),
		created: time::OffsetDateTime::UNIX_EPOCH,
		last_updated,
	}
}

/// The test deployment, with an environment variable that reads a secret.
fn test_deployment_with_secret(
	runner_id: Uuid,
	secret_id: Uuid,
) -> (Deployment, DeploymentRunningDetails) {
	let (deployment, mut details) = test_deployment(runner_id);
	details.environment_variables.insert(
		"API_KEY".to_string(),
		EnvironmentVariableValue::Secret {
			from_secret: secret_id,
		},
	);
	(deployment, details)
}

// The WebSocket loop on its own

#[tokio::test]
async fn ws_connects_and_sends_handshake() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;

	let _websocket = spawn_websocket(&setup);

	periodic_check(|| server.handshakes(runner_id) == 1, Duration::from_secs(5)).await;
	// It resyncs before anything else, and records that it has.
	assert!(next_resync(&setup.database, None).await.is_some());
}

/// The API can regenerate the tunnel token, so it is fetched on every connect,
/// and the runner's own objects are reconciled when it changed.
#[tokio::test]
async fn the_tunnel_token_is_stored_on_every_connect() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let set_token = |token: &str| {
		server
			.ingress_tokens
			.lock()
			.unwrap()
			.insert(runner_id, token.to_string());
	};
	let stored = || setup.mock_state.ingress_token.lock().unwrap().clone();
	set_token("first");

	let mut websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;
	assert_eq!(stored().as_deref(), Some("first"));
	// Once for the token, and once by the resync.
	assert_eq!(websocket.queued_keys(), [Key::System, Key::System]);

	// The same token again changes nothing.
	server.disconnect_runner(runner_id);
	let resync = next_resync(&setup.database, resync).await;
	assert_eq!(websocket.queued_keys(), [Key::System]);

	set_token("second");
	server.disconnect_runner(runner_id);
	next_resync(&setup.database, resync).await;
	assert_eq!(stored().as_deref(), Some("second"));
	assert_eq!(websocket.queued_keys(), [Key::System, Key::System]);
}

/// A self-hosted instance serves its API under `/api`, so that is where the
/// stream is opened and where every request goes.
#[tokio::test]
async fn a_self_hosted_instance_is_reached_under_its_api_path() {
	let (server, mut setup) = managed().await;
	setup.config.instance = "http://localhost:3000".parse().unwrap();
	let workspace_id = setup.config.workspace_id;
	let runner_id = setup.config.runner_id;
	server
		.ingress_tokens
		.lock()
		.unwrap()
		.insert(runner_id, "token".to_string());
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(runner_id);
	server.add_deployment(WithId::new(id, deployment), details);

	let _websocket = spawn_websocket(&setup);
	next_resync(&setup.database, None).await;
	assert!(is_live(&setup.database, id).await);

	let paths = server.paths(workspace_id);
	for path in [
		format!("/api/workspace/{workspace_id}/runner/{runner_id}/stream"),
		format!("/api/workspace/{workspace_id}/runner/{runner_id}/ingress-token"),
		format!("/api/workspace/{workspace_id}/deployment"),
		format!("/api/workspace/{workspace_id}/deployment/{id}"),
		format!("/api/workspace/{workspace_id}/managed-url"),
		format!("/api/workspace/{workspace_id}/secret"),
	] {
		assert!(paths.contains(&path), "{path} is not in {paths:?}");
	}
	assert!(
		paths.iter().all(|path| path.starts_with("/api/")),
		"{paths:?}"
	);
}

/// Each message is written to the database, and queues the keys it affects: a
/// deployment's own key and `System`, since its ports and whether it should
/// run decide routes; `System` alone for a managed URL; and for a secret, the
/// deployments that use it.
#[tokio::test]
async fn messages_update_the_database_and_queue_what_they_affect() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let mut websocket = spawn_websocket(&setup);
	next_resync(&setup.database, None).await;
	websocket.queued_keys();

	let id = Uuid::new_v4();
	let secret_id = Uuid::new_v4();
	let (deployment, mut details) = test_deployment_with_secret(runner_id, secret_id);
	details
		.ports
		.insert(StringifiedU16::new(80), ExposedPortType::Http);
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
			deployment: WithId::new(id, deployment),
			running_details: details.clone(),
		},
	);
	assert_eq!(
		websocket.next_keys(2).await,
		[Key::Deployment(id), Key::System]
	);
	let (_, stored) = db_helpers::get_local_deployment_info(&setup.database, id)
		.await
		.unwrap();
	assert_eq!(stored, details);

	let managed_url_id = Uuid::new_v4();
	let domain_id = Uuid::new_v4();
	server
		.domains
		.lock()
		.unwrap()
		.insert(domain_id, "example.com".to_string());
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::ManagedUrlUpdated {
			managed_url: WithId::new(managed_url_id, managed_url(id, domain_id)),
		},
	);
	assert_eq!(websocket.next_keys(1).await, [Key::System]);
	assert_eq!(
		sqlx::query("SELECT host FROM managed_url WHERE id = $1")
			.bind(managed_url_id)
			.fetch_one(&setup.database)
			.await
			.unwrap()
			.get::<String, _>("host"),
		"app.example.com"
	);

	// A secret doesn't touch routes. Another deployment that doesn't use it
	// isn't queued either.
	let other_id = Uuid::new_v4();
	let (other, other_details) = test_deployment(runner_id);
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
			deployment: WithId::new(other_id, other),
			running_details: other_details,
		},
	);
	websocket.next_keys(2).await;
	let last_updated = time::OffsetDateTime::now_utc();
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::SecretUpdated {
			id: secret_id,
			last_updated,
		},
	);
	assert_eq!(websocket.next_keys(1).await, [Key::Deployment(id)]);
	assert_eq!(
		db_helpers::get_local_secret_versions(&setup.database, id)
			.await
			.unwrap(),
		[(secret_id, last_updated)].into()
	);

	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::ManagedUrlDeleted { id: managed_url_id },
	);
	assert_eq!(websocket.next_keys(1).await, [Key::System]);
	assert!(
		!row_exists(
			&setup.database,
			"SELECT 1 FROM managed_url WHERE id = $1",
			managed_url_id
		)
		.await
	);

	// A deleted deployment keeps its rows, marked: removing them is for the
	// controller, once the backend is clean.
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentDeleted { id },
	);
	assert_eq!(
		websocket.next_keys(2).await,
		[Key::Deployment(id), Key::System]
	);
	assert!(setup.has_deployment_row(id).await);
	assert!(!is_live(&setup.database, id).await);

	// And if it comes back, it is live again.
	let (deployment, details) = test_deployment(runner_id);
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
			deployment: WithId::new(id, deployment),
			running_details: details,
		},
	);
	websocket.next_keys(2).await;
	assert!(is_live(&setup.database, id).await);
}

#[tokio::test]
async fn deployment_updated_for_another_runner_is_ignored() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let mut websocket = spawn_websocket(&setup);
	next_resync(&setup.database, None).await;
	websocket.queued_keys();

	let other_id = Uuid::new_v4();
	let id = Uuid::new_v4();
	for (id, runner) in [(other_id, Uuid::new_v4()), (id, runner_id)] {
		let (deployment, details) = test_deployment(runner);
		server.send_to_runner(
			runner_id,
			&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
				deployment: WithId::new(id, deployment),
				running_details: details,
			},
		);
	}

	// Messages are handled in order, so the other runner's came first.
	assert_eq!(
		websocket.next_keys(2).await,
		[Key::Deployment(id), Key::System]
	);
	assert!(!setup.has_deployment_row(other_id).await);
}

/// A message that fails, in its handler or because it can't even be read, is
/// logged and made up for by a resync. The connection stays.
#[tokio::test]
async fn a_failed_message_schedules_a_resync_and_keeps_the_connection() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let mut websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;

	// A managed URL on a domain the API then can't find.
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::ManagedUrlUpdated {
			managed_url: WithId::new(Uuid::new_v4(), managed_url(Uuid::new_v4(), Uuid::new_v4())),
		},
	);
	let resync = next_resync(&setup.database, resync).await;

	// A message from an API newer than this runner.
	server.send_raw_to_runner(
		runner_id,
		r#"{"type":"somethingFromTheFuture","id":"0"}"#.to_string(),
	);
	next_resync(&setup.database, resync).await;

	assert_eq!(server.handshakes(runner_id), 1);

	// And the connection still works.
	websocket.queued_keys();
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(runner_id);
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
			deployment: WithId::new(id, deployment),
			running_details: details,
		},
	);
	assert_eq!(
		websocket.next_keys(2).await,
		[Key::Deployment(id), Key::System]
	);
}

/// Every status is sent as it comes, the same one twice included: the runner
/// keeps no record of what the API has. One that arrives while disconnected is
/// dropped.
#[tokio::test]
async fn statuses_are_sent_as_they_come_and_dropped_while_disconnected() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;
	let id = Uuid::new_v4();

	for _ in 0..2 {
		websocket
			.statuses
			.send((id, ObservedDeploymentStatus::Running))
			.unwrap();
	}
	periodic_check(
		|| server.reported_statuses(runner_id, id).len() == 2,
		Duration::from_secs(5),
	)
	.await;

	server.set_rejected(runner_id, true);
	periodic_check(
		|| server.rejected_attempts(runner_id) >= 1,
		Duration::from_secs(10),
	)
	.await;
	websocket
		.statuses
		.send((id, ObservedDeploymentStatus::Crashing))
		.unwrap();
	server.set_rejected(runner_id, false);
	// It is back once it has resynced on the new connection.
	next_resync(&setup.database, resync).await;

	websocket
		.statuses
		.send((id, ObservedDeploymentStatus::Stopped))
		.unwrap();
	periodic_check(
		|| server.reported_statuses(runner_id, id).len() == 3,
		Duration::from_secs(5),
	)
	.await;
	assert_eq!(
		server.reported_statuses(runner_id, id),
		[
			ObservedDeploymentStatus::Running,
			ObservedDeploymentStatus::Running,
			ObservedDeploymentStatus::Stopped
		]
	);
}

/// While the API turns the runner away, it keeps trying, and nothing it has is
/// touched. Once it is let back in, it resyncs.
#[tokio::test]
async fn rejected_token_keeps_retrying_without_touching_deployments() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(runner_id);
	// Upstream keeps the deployment, so the resync after recovering keeps it
	// too.
	server.add_deployment(WithId::new(id, deployment), details);
	let mut websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;
	assert!(is_live(&setup.database, id).await);
	websocket.queued_keys();

	// The token is regenerated: upstream drops the stream and turns every
	// reconnect away.
	server.set_rejected(runner_id, true);
	periodic_check(
		|| server.rejected_attempts(runner_id) >= 2,
		Duration::from_secs(10),
	)
	.await;

	assert!(is_live(&setup.database, id).await);
	assert_eq!(websocket.queued_keys(), []);
	assert_eq!(last_resync(&setup.database).await, resync);
	assert!(!websocket.handle.is_finished());

	// A new token is in place: the runner reconnects on its own.
	server.set_rejected(runner_id, false);
	next_resync(&setup.database, resync).await;

	assert_eq!(server.handshakes(runner_id), 2);
	assert!(is_live(&setup.database, id).await);
	assert_eq!(websocket.queued_keys(), [Key::System, Key::Deployment(id)]);
}

/// A resync writes only what differs from the database, marks a deployment the
/// API no longer lists as deleted instead of removing it, removes the managed
/// URLs and secrets that are gone, and queues every key, changed or not.
#[tokio::test]
async fn resync_applies_only_the_differences_and_queues_every_key() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;

	// Every deployment carries an env var, so rewriting one re-inserts it.
	let [unchanged_id, changed_id, removed_id] = [(); 3].map(|()| Uuid::new_v4());
	let (deployment, mut details) = test_deployment(runner_id);
	details.environment_variables.insert(
		"KEY".to_string(),
		EnvironmentVariableValue::String("value".to_string()),
	);
	for id in [unchanged_id, changed_id, removed_id] {
		server.add_deployment(WithId::new(id, deployment.clone()), details.clone());
	}
	// Another runner's deployment, which the list's filter leaves out.
	let other_id = Uuid::new_v4();
	let (other, other_details) = test_deployment(Uuid::new_v4());
	server.add_deployment(WithId::new(other_id, other), other_details);

	// Both managed URLs are on the same domain, which is looked up once.
	let domain_id = Uuid::new_v4();
	let [kept_url_id, removed_url_id, other_url_id] = [(); 3].map(|()| Uuid::new_v4());
	for (managed_url_id, deployment_id) in [
		(kept_url_id, unchanged_id),
		(removed_url_id, removed_id),
		(other_url_id, other_id),
	] {
		server.add_managed_url(
			WithId::new(managed_url_id, managed_url(deployment_id, domain_id)),
			"example.com",
		);
	}

	let [rotated_secret_id, kept_secret_id, removed_secret_id] = [(); 3].map(|()| Uuid::new_v4());
	for secret_id in [rotated_secret_id, kept_secret_id, removed_secret_id] {
		server.add_secret(WithId::new(
			secret_id,
			secret(time::OffsetDateTime::UNIX_EPOCH),
		));
	}

	let mut websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;

	for id in [unchanged_id, changed_id, removed_id] {
		assert!(is_live(&setup.database, id).await);
	}
	assert!(!setup.has_deployment_row(other_id).await);
	let hosts = sqlx::query("SELECT id, host FROM managed_url")
		.fetch_all(&setup.database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| (row.get::<Uuid, _>("id"), row.get::<String, _>("host")))
		.collect::<BTreeMap<_, _>>();
	assert_eq!(
		hosts,
		[kept_url_id, removed_url_id]
			.map(|id| (id, "app.example.com".to_string()))
			.into()
	);
	assert_eq!(
		websocket.queued_keys().into_iter().collect::<BTreeSet<_>>(),
		[
			Key::System,
			Key::Deployment(unchanged_id),
			Key::Deployment(changed_id),
			Key::Deployment(removed_id)
		]
		.into()
	);

	// From here on, log every row the resync writes.
	for statement in [
		"CREATE TABLE write_log(id TEXT NOT NULL)",
		"CREATE TRIGGER log_deployment AFTER UPDATE ON deployment BEGIN INSERT INTO write_log VALUES (NEW.id); END",
		"CREATE TRIGGER log_env AFTER INSERT ON deployment_environment_variable BEGIN INSERT INTO write_log VALUES (NEW.deployment_id); END",
		"CREATE TRIGGER log_url_insert AFTER INSERT ON managed_url BEGIN INSERT INTO write_log VALUES (NEW.id); END",
		"CREATE TRIGGER log_url_update AFTER UPDATE ON managed_url BEGIN INSERT INTO write_log VALUES (NEW.id); END",
		"CREATE TRIGGER log_secret_insert AFTER INSERT ON secret BEGIN INSERT INTO write_log VALUES (NEW.id); END",
		"CREATE TRIGGER log_secret_update AFTER UPDATE ON secret BEGIN INSERT INTO write_log VALUES (NEW.id); END",
	] {
		sqlx::query(statement)
			.execute(&setup.database)
			.await
			.unwrap();
	}

	server.add_deployment(
		WithId::new(
			changed_id,
			Deployment {
				image_tag: "v2".to_string(),
				..deployment
			},
		),
		details,
	);
	server.remove_deployment(removed_id);
	let rotated = time::OffsetDateTime::now_utc();
	server.add_secret(WithId::new(rotated_secret_id, secret(rotated)));
	server.remove_secret(removed_secret_id);

	server.disconnect_runner(runner_id);
	next_resync(&setup.database, resync).await;

	// Only what changed was written.
	let written = sqlx::query("SELECT id FROM write_log")
		.fetch_all(&setup.database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| row.get::<Uuid, _>("id"))
		.collect::<BTreeSet<_>>();
	assert_eq!(written, [changed_id, removed_id, rotated_secret_id].into());

	let (changed, _) = db_helpers::get_local_deployment_info(&setup.database, changed_id)
		.await
		.unwrap();
	assert_eq!(changed.image_tag, "v2");
	assert!(is_live(&setup.database, unchanged_id).await);

	// The removed deployment is marked, not gone. Its managed URL is gone.
	assert!(setup.has_deployment_row(removed_id).await);
	assert!(!is_live(&setup.database, removed_id).await);
	let managed_urls = sqlx::query("SELECT id FROM managed_url")
		.fetch_all(&setup.database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| row.get::<Uuid, _>("id"))
		.collect::<Vec<_>>();
	assert_eq!(managed_urls, [kept_url_id]);

	let secrets = sqlx::query("SELECT id, last_updated FROM secret")
		.fetch_all(&setup.database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| {
			(
				row.get::<Uuid, _>("id"),
				row.get::<time::OffsetDateTime, _>("last_updated"),
			)
		})
		.collect::<BTreeMap<_, _>>();
	assert_eq!(
		secrets,
		[
			(rotated_secret_id, rotated),
			(kept_secret_id, time::OffsetDateTime::UNIX_EPOCH)
		]
		.into()
	);

	// Every key is queued, the unchanged and the removed deployment included.
	assert_eq!(
		websocket.queued_keys().into_iter().collect::<BTreeSet<_>>(),
		[
			Key::System,
			Key::Deployment(unchanged_id),
			Key::Deployment(changed_id),
			Key::Deployment(removed_id)
		]
		.into()
	);
}

/// A list call failing mid-resync leaves the database as it was, even for
/// resources that are gone upstream, and the connection up. The resync is
/// tried again, and goes through once every list succeeds.
async fn assert_failed_list_keeps_local_state(list: &'static str, status: StatusCode) {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let workspace_id = setup.config.workspace_id;
	let id = Uuid::new_v4();
	let secret_id = Uuid::new_v4();
	let (deployment, details) = test_deployment(runner_id);
	server.add_deployment(WithId::new(id, deployment), details);
	server.add_secret(WithId::new(
		secret_id,
		secret(time::OffsetDateTime::UNIX_EPOCH),
	));

	let mut websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;
	assert!(is_live(&setup.database, id).await);
	websocket.queued_keys();

	server.remove_deployment(id);
	server.remove_secret(secret_id);
	server.fail_list(workspace_id, list, status);
	let failed = server.list_calls(workspace_id, list);
	server.disconnect_runner(runner_id);
	periodic_check(
		|| server.list_calls(workspace_id, list) > failed,
		Duration::from_secs(15),
	)
	.await;
	tokio::time::sleep(Duration::from_millis(500)).await;

	assert!(is_live(&setup.database, id).await);
	assert!(
		row_exists(
			&setup.database,
			"SELECT 1 FROM secret WHERE id = $1",
			secret_id
		)
		.await
	);
	assert_eq!(last_resync(&setup.database).await, resync);
	assert_eq!(websocket.queued_keys(), []);

	// It is retried two seconds after it failed, on the same connection.
	server.clear_list_errors(workspace_id);
	next_resync(&setup.database, resync).await;

	assert_eq!(server.handshakes(runner_id), 2);
	assert!(!is_live(&setup.database, id).await);
	assert!(
		!row_exists(
			&setup.database,
			"SELECT 1 FROM secret WHERE id = $1",
			secret_id
		)
		.await
	);
}

#[tokio::test]
async fn full_resync_keeps_local_state_when_a_list_is_rate_limited() {
	assert_failed_list_keeps_local_state("deployment", StatusCode::TOO_MANY_REQUESTS).await;
}

#[tokio::test]
async fn full_resync_keeps_local_state_when_a_later_list_fails() {
	assert_failed_list_keeps_local_state("secret", StatusCode::SERVICE_UNAVAILABLE).await;
}

/// A deployment can move to another runner between being listed and being
/// read. It isn't this runner's any more, so the resync leaves it out.
#[tokio::test]
async fn resync_skips_a_deployment_that_moved_after_it_was_listed() {
	let (server, setup) = managed().await;
	let moved_id = Uuid::new_v4();
	let (moved, details) = test_deployment(Uuid::new_v4());
	server.add_deployment(WithId::new(moved_id, moved), details);
	server
		.listed_for_every_runner
		.lock()
		.unwrap()
		.insert(moved_id);

	let _websocket = spawn_websocket(&setup);
	next_resync(&setup.database, None).await;

	assert!(!setup.has_deployment_row(moved_id).await);
}

/// The lists are read a page at a time, so a deployment deleted between two
/// pages moves the rest up, and the next page skips one. A resync that sees a
/// list's total change writes nothing and starts over, instead of reading the
/// skipped deployment as deleted.
#[tokio::test]
async fn a_resync_starts_over_when_a_list_changes_between_pages() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let workspace_id = setup.config.workspace_id;
	// One more than a page holds. The server lists them in the order of their
	// IDs, so the last one is alone on the second page.
	let ids = (0..=ListResourceQuery::DEFAULT_PAGE_SIZE)
		.map(|_| Uuid::new_v4())
		.collect::<BTreeSet<_>>();
	for id in &ids {
		let (deployment, details) = test_deployment(runner_id);
		server.add_deployment(WithId::new(*id, deployment), details);
	}
	let (first, last) = (*ids.first().unwrap(), *ids.last().unwrap());

	let _websocket = spawn_websocket(&setup);
	let resync = next_resync(&setup.database, None).await;
	assert!(is_live(&setup.database, last).await);

	// The first one is deleted once the first page has been read, which moves
	// the last one onto that page.
	*server.removed_before_second_page.lock().unwrap() = Some(first);
	let listed = server.list_calls(workspace_id, "deployment");
	server.disconnect_runner(runner_id);
	next_resync(&setup.database, resync).await;

	// Both pages, and then the one page that is left.
	assert_eq!(server.list_calls(workspace_id, "deployment"), listed + 3);
	assert!(is_live(&setup.database, last).await);
	assert!(!is_live(&setup.database, first).await);
}

/// A resync that can't write to the database is tried again after 2s, 4s, 8s
/// and 16s. The fifth failure in a row ends the loop with the error, and the
/// runner with it: nothing else would notice that the desired state has
/// stopped updating.
#[tokio::test]
async fn five_failed_resync_writes_in_a_row_end_the_loop() {
	let (server, setup) = managed().await;
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(setup.config.runner_id);
	server.add_deployment(WithId::new(id, deployment), details);
	// Reads work, and so does every write but the resync's last.
	sqlx::query(
		"CREATE TRIGGER disk_full BEFORE INSERT ON meta_data WHEN NEW.id = 'last_resync' BEGIN SELECT RAISE(ABORT, 'disk full'); END",
	)
	.execute(&setup.database)
	.await
	.unwrap();

	let websocket = spawn_websocket(&setup);
	let result = tokio::time::timeout(Duration::from_secs(45), websocket.handle)
		.await
		.expect("the WebSocket loop didn't end")
		.unwrap();

	assert!(matches!(result, Err(RunnerError::DatabaseError(_))));
	assert_eq!(
		server.list_calls(setup.config.workspace_id, "deployment"),
		5
	);
	// Nothing of a failed resync is kept, and none of them dropped the
	// connection.
	assert!(!setup.has_deployment_row(id).await);
	assert!(last_resync(&setup.database).await.is_none());
	assert_eq!(server.handshakes(setup.config.runner_id), 1);
}

// The controller, where it asks the API before deleting

/// A deployment that is applied and running, reconciled until it is settled.
async fn applied_deployment(setup: &TestSetup) -> Uuid {
	let id = setup.create_test_deployment().await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.sent_statuses();
	id
}

/// Nothing is deleted while the API says the deployment is still on this
/// runner, whatever the database says. The key is pending, which isn't a
/// failure: nothing backs off, and its status is left as it was.
#[tokio::test]
async fn nothing_is_deleted_while_the_api_has_the_deployment_on_this_runner() {
	let (server, setup) = managed().await;
	let id = applied_deployment(&setup).await;
	let (deployment, details) = test_deployment(setup.config.runner_id);
	server.add_deployment(WithId::new(id, deployment), details);

	// Marked as deleted, and then with no row at all.
	setup.mark_deployment_deleted(id).await;
	for _ in 0..2 {
		let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();

		assert_eq!(
			progress,
			ReconcileOutcome::RequeueAfter(Duration::from_secs(30))
		);
		assert!(setup.mock_state.held(id).is_some());
		assert!(
			!setup
				.mock_state
				.has_call(|c| *c == ExecutorCall::Delete(id))
		);
		assert_eq!(setup.sent_statuses(), []);

		let mut connection = setup.database.acquire().await.unwrap();
		db_helpers::delete_deployment_in_database(&mut connection, id)
			.await
			.unwrap();
	}
}

/// When the API can't say whether the deployment is still on this runner,
/// nothing is deleted either, and the reconcile fails so that it is retried.
#[tokio::test]
async fn nothing_is_deleted_when_the_api_cant_be_asked() {
	let (server, setup) = managed().await;
	let id = applied_deployment(&setup).await;
	server.failing_deployments.lock().unwrap().insert(id);
	setup.mark_deployment_deleted(id).await;

	let result = setup.reconcile(Key::Deployment(id)).await;

	assert!(matches!(result, Err(RunnerError::UpstreamServerError(_))));
	assert!(setup.mock_state.held(id).is_some());
	assert!(setup.has_deployment_row(id).await);
	assert!(
		!setup
			.mock_state
			.has_call(|c| *c == ExecutorCall::Delete(id))
	);
}

/// A deployment the API has on another runner, or doesn't have at all, is
/// deleted here, and its rows go once the backend is clean.
#[tokio::test]
async fn a_deployment_the_api_no_longer_has_here_is_deleted() {
	let (server, setup) = managed().await;
	let moved = applied_deployment(&setup).await;
	let gone = applied_deployment(&setup).await;
	let unknown = Uuid::new_v4();
	let (deployment, details) = test_deployment(Uuid::new_v4());
	server.add_deployment(WithId::new(moved, deployment), details);
	setup.mock_state.hold(unknown);
	setup.mark_deployment_deleted(moved).await;
	setup.mark_deployment_deleted(gone).await;

	// One that is marked as deleted, and one that never had a row.
	for id in [moved, gone, unknown] {
		let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();

		assert_eq!(progress, ReconcileOutcome::Done);
		assert!(setup.mock_state.held(id).is_none());
		assert!(!setup.has_deployment_row(id).await);
	}
	assert_eq!(setup.sent_statuses(), []);
}

/// A deployment that comes back while the backend is being cleaned keeps its
/// rows. Whatever brought it back queued its key, so it is applied again.
#[tokio::test]
async fn a_deployment_restored_during_its_delete_keeps_its_rows() {
	let (_server, setup) = managed().await;
	let id = applied_deployment(&setup).await;
	setup.mark_deployment_deleted(id).await;
	let (started, has_started) = oneshot::channel();
	let (release, released) = oneshot::channel();
	*setup.mock_state.delete_gate.lock().unwrap() = Some((started, released));

	let (progress, ()) = tokio::join!(setup.reconcile(Key::Deployment(id)), async {
		has_started.await.unwrap();
		let (deployment, details) = test_deployment(setup.config.runner_id);
		setup.upsert_deployment(id, deployment, details).await;
		release.send(()).unwrap();
	});

	assert_eq!(progress.unwrap(), ReconcileOutcome::Done);
	assert!(is_live(&setup.database, id).await);
	assert!(setup.mock_state.held(id).is_none());
}

/// A delete that has to wait is pending: only its key is queued again, and it
/// resumes where it was. Being pending isn't a failure, so it clears the key's
/// failures in a row.
#[tokio::test]
async fn a_pending_delete_requeues_only_its_key_and_resumes() {
	let (_server, setup) = managed().await;
	let id = applied_deployment(&setup).await;
	let other = applied_deployment(&setup).await;
	setup.mark_deployment_deleted(id).await;
	// It fails, waits, fails again and then goes through. Neither failure is
	// the second in a row.
	setup.mock_state.script(
		ExecutorCall::Delete(id),
		[
			Outcome::Fail,
			Outcome::Pending(Duration::from_secs(2)),
			Outcome::Fail,
		],
	);
	let observed_other = setup
		.mock_state
		.call_count(|c| *c == ExecutorCall::Observe(other));

	let mut controller = setup.spawn_controller();

	wait_until(
		async || !setup.has_deployment_row(id).await,
		Duration::from_secs(10),
	)
	.await;
	assert_eq!(
		setup
			.mock_state
			.call_count(|c| *c == ExecutorCall::Delete(id)),
		4
	);
	assert!(setup.mock_state.held(id).is_none());
	// Everything else was reconciled once, by the sweep.
	assert_eq!(
		setup
			.mock_state
			.call_count(|c| *c == ExecutorCall::Observe(other)),
		observed_other + 1
	);
	assert_eq!(
		setup
			.mock_state
			.call_count(|c| *c == ExecutorCall::ReconcileSystem),
		1
	);
	assert_eq!(
		controller.sent_statuses(),
		[(other, ObservedDeploymentStatus::Running)]
	);
}

/// The sweep queues every key there is: every deployment in the database, the
/// runner's own objects, and what only the backend holds, which is how
/// something no row owns gets removed.
#[tokio::test]
async fn the_sweep_queues_every_key_even_one_only_the_backend_holds() {
	let (_server, setup) = managed().await;
	let desired = setup.create_test_deployment().await;
	let orphan = Uuid::new_v4();
	setup.mock_state.hold(orphan);

	let _controller = setup.spawn_controller();

	let mock = setup.mock_state.clone();
	periodic_check(
		move || {
			mock.has_call(|c| *c == ExecutorCall::Upsert(desired)) &&
				mock.has_call(|c| *c == ExecutorCall::ReconcileSystem) &&
				mock.held(orphan).is_none()
		},
		Duration::from_secs(5),
	)
	.await;
	assert_eq!(
		setup
			.mock_state
			.call_count(|c| *c == ExecutorCall::Delete(orphan)),
		1
	);
}

// Both loops together

/// A deployment goes from the API to the backend, its status goes back, and a
/// delete takes it off the backend and out of the database.
#[tokio::test]
async fn a_deployment_flows_to_the_backend_and_its_status_back() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	spawn_runner(&setup);
	next_resync(&setup.database, None).await;

	let id = Uuid::new_v4();
	let (mut deployment, details) = test_deployment(runner_id);
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
			deployment: WithId::new(id, deployment.clone()),
			running_details: details.clone(),
		},
	);
	periodic_check(
		|| {
			server.reported_statuses(runner_id, id) ==
				[
					ObservedDeploymentStatus::Running,
					ObservedDeploymentStatus::Running,
				]
		},
		Duration::from_secs(15),
	)
	.await;
	assert_eq!(upserts(&setup, id), 1);

	deployment.image_tag = "v2".to_string();
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
			deployment: WithId::new(id, deployment),
			running_details: details,
		},
	);
	let mock = setup.mock_state.clone();
	periodic_check(
		move || mock.call_count(|c| *c == ExecutorCall::Upsert(id)) == 2,
		Duration::from_secs(5),
	)
	.await;

	// The API doesn't have it any more, so it goes.
	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::DeploymentDeleted { id },
	);
	wait_until(
		async || !setup.has_deployment_row(id).await,
		Duration::from_secs(5),
	)
	.await;
	assert!(setup.mock_state.held(id).is_none());
}

/// #314: what the API has of a deployment is put right after every reconnect.
/// A status that changed while disconnected was dropped, and goes out once
/// the resync on the new connection has queued every key.
#[tokio::test]
async fn a_status_dropped_while_disconnected_goes_out_on_reconnect() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(runner_id);
	// Listed by the API, so the resync on reconnect keeps it.
	server.add_deployment(WithId::new(id, deployment), details);
	spawn_runner(&setup);
	periodic_check(
		|| {
			server.reported_statuses(runner_id, id).last() ==
				Some(&ObservedDeploymentStatus::Running)
		},
		Duration::from_secs(15),
	)
	.await;

	server.set_rejected(runner_id, true);
	periodic_check(
		|| server.rejected_attempts(runner_id) >= 1,
		Duration::from_secs(10),
	)
	.await;
	// It starts crashing, and the controller sees it, with nowhere to send it.
	let observed = setup
		.mock_state
		.call_count(|c| *c == ExecutorCall::Observe(id));
	setup
		.mock_state
		.statuses
		.lock()
		.unwrap()
		.insert(id, ObservedDeploymentStatus::Crashing);
	setup.mock_state.emit(Key::Deployment(id));
	let mock = setup.mock_state.clone();
	periodic_check(
		move || mock.call_count(|c| *c == ExecutorCall::Observe(id)) > observed,
		Duration::from_secs(5),
	)
	.await;
	assert!(
		!server
			.reported_statuses(runner_id, id)
			.contains(&ObservedDeploymentStatus::Crashing)
	);

	server.set_rejected(runner_id, false);

	periodic_check(
		|| {
			server.reported_statuses(runner_id, id).last() ==
				Some(&ObservedDeploymentStatus::Crashing)
		},
		Duration::from_secs(20),
	)
	.await;
	// Nothing was applied to get there.
	assert_eq!(upserts(&setup, id), 1);
}

/// A rotated secret re-applies the deployments that use it, and only those. One
/// that is stopped is applied again as stopped: it isn't started, not even
/// briefly.
#[tokio::test]
async fn a_secret_rotation_reapplies_only_the_deployments_using_it() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	spawn_runner(&setup);
	next_resync(&setup.database, None).await;

	let secret_id = Uuid::new_v4();
	let [uses_id, stopped_id, other_id] = [(); 3].map(|()| Uuid::new_v4());
	let (uses, uses_details) = test_deployment_with_secret(runner_id, secret_id);
	let stopped = Deployment {
		should_run: false,
		..uses.clone()
	};
	let (other, other_details) = test_deployment(runner_id);
	for (id, deployment, details) in [
		(uses_id, uses, uses_details.clone()),
		(stopped_id, stopped, uses_details),
		(other_id, other, other_details),
	] {
		server.send_to_runner(
			runner_id,
			&StreamRunnerDataForWorkspaceServerMsg::DeploymentUpdated {
				deployment: WithId::new(id, deployment),
				running_details: details,
			},
		);
	}
	let mock = setup.mock_state.clone();
	periodic_check(
		move || {
			[uses_id, stopped_id, other_id]
				.iter()
				.all(|id| mock.has_call(|c| *c == ExecutorCall::Upsert(*id)))
		},
		Duration::from_secs(5),
	)
	.await;

	server.send_to_runner(
		runner_id,
		&StreamRunnerDataForWorkspaceServerMsg::SecretUpdated {
			id: secret_id,
			last_updated: time::OffsetDateTime::now_utc(),
		},
	);

	let mock = setup.mock_state.clone();
	periodic_check(
		move || {
			[uses_id, stopped_id]
				.iter()
				.all(|id| mock.call_count(|c| *c == ExecutorCall::Upsert(*id)) == 2)
		},
		Duration::from_secs(5),
	)
	.await;
	tokio::time::sleep(Duration::from_millis(500)).await;
	assert_eq!(upserts(&setup, other_id), 1);
	assert!(!setup.mock_state.held(stopped_id).unwrap().should_run);
	assert!(
		!server
			.reported_statuses(runner_id, stopped_id)
			.contains(&ObservedDeploymentStatus::Deploying)
	);
}

/// A rotation that happened while the runner was disconnected never arrives as
/// a message. The resync brings the secret's new version, and the deployment
/// is applied again because of it.
#[tokio::test]
async fn full_resync_reapplies_deployment_after_missed_rotation() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let id = Uuid::new_v4();
	let secret_id = Uuid::new_v4();
	let (deployment, details) = test_deployment_with_secret(runner_id, secret_id);
	server.add_deployment(WithId::new(id, deployment), details);
	server.add_secret(WithId::new(
		secret_id,
		secret(time::OffsetDateTime::UNIX_EPOCH),
	));
	spawn_runner(&setup);
	let resync = next_resync(&setup.database, None).await;
	let mock = setup.mock_state.clone();
	periodic_check(
		move || mock.call_count(|c| *c == ExecutorCall::Upsert(id)) == 1,
		Duration::from_secs(5),
	)
	.await;

	let rotated = time::OffsetDateTime::now_utc();
	server.add_secret(WithId::new(secret_id, secret(rotated)));
	server.disconnect_runner(runner_id);
	next_resync(&setup.database, resync).await;

	let mock = setup.mock_state.clone();
	periodic_check(
		move || mock.call_count(|c| *c == ExecutorCall::Upsert(id)) == 2,
		Duration::from_secs(5),
	)
	.await;
	assert_eq!(
		db_helpers::get_local_secret_versions(&setup.database, id)
			.await
			.unwrap(),
		[(secret_id, rotated)].into()
	);
}

/// If the database wrongly says a deployment is deleted, nothing of it is
/// removed, and the next resync puts the database right without anything being
/// applied again.
#[tokio::test]
async fn a_resync_restores_a_deployment_the_api_still_has_here() {
	let (server, setup) = managed().await;
	let runner_id = setup.config.runner_id;
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(runner_id);
	server.add_deployment(WithId::new(id, deployment), details);
	spawn_runner(&setup);
	let resync = next_resync(&setup.database, None).await;
	periodic_check(
		|| {
			server.reported_statuses(runner_id, id).last() ==
				Some(&ObservedDeploymentStatus::Running)
		},
		Duration::from_secs(15),
	)
	.await;

	setup.mark_deployment_deleted(id).await;
	let observed = setup
		.mock_state
		.call_count(|c| *c == ExecutorCall::Observe(id));
	setup.mock_state.emit(Key::Deployment(id));
	let mock = setup.mock_state.clone();
	periodic_check(
		move || mock.call_count(|c| *c == ExecutorCall::Observe(id)) > observed,
		Duration::from_secs(5),
	)
	.await;
	tokio::time::sleep(Duration::from_millis(500)).await;
	assert!(setup.mock_state.held(id).is_some());

	server.disconnect_runner(runner_id);
	next_resync(&setup.database, resync).await;

	assert!(is_live(&setup.database, id).await);
	let reported = server.reported_statuses(runner_id, id).len();
	periodic_check(
		|| server.reported_statuses(runner_id, id).len() > reported,
		Duration::from_secs(5),
	)
	.await;
	assert_eq!(upserts(&setup, id), 1);
	assert!(
		!setup
			.mock_state
			.has_call(|c| *c == ExecutorCall::Delete(id))
	);
}

// The runner as a whole

/// The controller doesn't start on a database that has never completed a
/// resync: it expects nothing, so everything on the host would look like
/// something to remove. That holds after a restart too, when the database is
/// no longer new, only still empty.
#[tokio::test]
async fn the_controller_waits_for_the_first_resync() {
	let server = managed_server::get_managed_server().await;
	let temp_dir = tempfile::TempDir::new().unwrap();
	let config = RunnerSettings {
		instance: Instance::Cloud,
		workspace_id: Uuid::new_v4(),
		runner_id: Uuid::new_v4(),
		api_token: "test-token".parse().unwrap(),
		user_agent: "integration-tests/0.1.0".parse().unwrap(),
		environment: RunningEnvironment::Development,
		database: DatabaseConfig {
			file: temp_dir
				.path()
				.join("test.db")
				.to_string_lossy()
				.to_string(),
			connection_limit: 5,
		},
		data: MockSettings::default(),
	};
	let runner_id = config.runner_id;
	server.register_runner(runner_id);
	server.set_rejected(runner_id, true);

	// An earlier start created the database, and never got to resync.
	let database = db::connect(&config.database).await.unwrap();
	db::initialize(&database, &config.clone().into_base())
		.await
		.unwrap();

	// The backend holds a deployment, as a host does whose database was lost.
	let mock = MockExecutorState::of(runner_id);
	let id = Uuid::new_v4();
	mock.hold(id);

	let runner = Runner::<MockExecutor>::init_with_config(config)
		.await
		.unwrap();
	tokio::spawn(async move {
		_ = runner.run().await;
	});

	// It keeps trying to connect, and does nothing else.
	periodic_check(
		|| server.rejected_attempts(runner_id) >= 2,
		Duration::from_secs(15),
	)
	.await;
	tokio::time::sleep(Duration::from_secs(2)).await;
	assert_eq!(*mock.calls.lock().unwrap(), [ExecutorCall::Initialize]);
	assert!(mock.held(id).is_some());

	// Once a resync has completed, it knows what should be there. The API
	// doesn't have the deployment, so now it goes.
	server.set_rejected(runner_id, false);
	next_resync(&database, None).await;
	periodic_check(
		|| mock.has_call(|c| *c == ExecutorCall::List) && mock.held(id).is_none(),
		Duration::from_secs(10),
	)
	.await;
}
