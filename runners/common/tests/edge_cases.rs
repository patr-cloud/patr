use common::runner::db_helpers;

use crate::prelude::*;

/// A deployment that was created without being started is applied like any
/// other, as a spec that doesn't run, and reads as stopped from the start.
#[tokio::test]
async fn create_with_deploy_on_create_false_stays_stopped() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(setup.config.runner_id);
	setup
		.upsert_deployment(
			id,
			Deployment {
				should_run: false,
				..deployment
			},
			details,
		)
		.await;

	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(
		setup
			.mock_state
			.call_count(|c| *c == ExecutorCall::Upsert(id)),
		1
	);
	assert!(!setup.mock_state.held(id).unwrap().should_run);
	// Once when it is applied, and once when it is looked at again.
	assert_eq!(
		setup.sent_statuses(),
		[
			(id, ObservedDeploymentStatus::Stopped),
			(id, ObservedDeploymentStatus::Stopped)
		]
	);
}

#[tokio::test]
async fn create_with_no_ports_still_upserts() {
	let setup = setup().await;
	// The test deployment has no ports, so it has no routes either.
	let id = setup.create_test_deployment().await;

	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.reconcile(Key::System).await.unwrap();

	assert!(setup.mock_state.held(id).is_some());
	assert_eq!(setup.mock_state.last_routes().unwrap(), []);
}

/// A deployment that is deleted before it was ever reconciled is never
/// applied: the sweep finds its rows, and they just go.
#[tokio::test]
async fn create_then_immediately_delete() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup.mark_deployment_deleted(id).await;

	let _controller = setup.spawn_controller();

	wait_until(
		async || !setup.has_deployment_row(id).await,
		Duration::from_secs(5),
	)
	.await;
	assert!(
		!setup
			.mock_state
			.has_call(|c| matches!(c, ExecutorCall::Upsert(_) | ExecutorCall::Delete(_)))
	);
}

/// Two changes in quick succession are one reconcile, of the last one.
#[tokio::test]
async fn update_twice_rapidly_applies_final_config() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let (mut deployment, details) = test_deployment(setup.config.runner_id);
	setup
		.upsert_deployment(id, deployment.clone(), details.clone())
		.await;
	let upserts = || {
		setup
			.mock_state
			.call_count(|c| *c == ExecutorCall::Upsert(id))
	};
	let controller = setup.spawn_controller();
	wait_until(async || upserts() == 1, Duration::from_secs(5)).await;
	let first = setup.mock_state.held(id).unwrap().spec_hash;

	for image_tag in ["v2", "v3"] {
		deployment.image_tag = image_tag.to_string();
		setup
			.upsert_deployment(id, deployment.clone(), details.clone())
			.await;
		controller.keys.send(Key::Deployment(id)).unwrap();
	}

	wait_until(async || upserts() == 2, Duration::from_secs(5)).await;
	tokio::time::sleep(Duration::from_millis(1500)).await;
	assert_eq!(upserts(), 2);
	assert_ne!(setup.mock_state.held(id).unwrap().spec_hash, first);

	// What is in the database now is what was applied.
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(), 2);
}

#[tokio::test]
async fn start_already_running_is_noop() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.mock_state.calls.lock().unwrap().clear();

	// The same deployment arrives again, as it does on every resync.
	let (deployment, details) = test_deployment(setup.config.runner_id);
	setup.upsert_deployment(id, deployment, details).await;
	let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(progress, ReconcileOutcome::Done);
	assert_eq!(
		*setup.mock_state.calls.lock().unwrap(),
		[ExecutorCall::Observe(id)]
	);
}

#[tokio::test]
async fn stop_already_stopped_is_noop() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let (deployment, details) = test_deployment(setup.config.runner_id);
	let stopped = Deployment {
		should_run: false,
		..deployment
	};
	setup
		.upsert_deployment(id, stopped.clone(), details.clone())
		.await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.mock_state.calls.lock().unwrap().clear();

	setup.upsert_deployment(id, stopped, details).await;
	let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(progress, ReconcileOutcome::Done);
	assert_eq!(
		*setup.mock_state.calls.lock().unwrap(),
		[ExecutorCall::Observe(id)]
	);
}

/// A Patr registry deployment keeps its variant through SQLite: it is stored
/// without a registry, and what is read back is an `Internal` with the same
/// repository, never an external registry that would be pulled without Patr's
/// credentials.
#[tokio::test]
async fn patr_registry_deployment_round_trips() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let repository_id = Uuid::new_v4();
	let (deployment, details) = test_deployment(setup.config.runner_id);
	setup
		.upsert_deployment(
			id,
			Deployment {
				registry: DeploymentRegistry::Internal { repository_id },
				current_live_digest: Some("sha256:abc".to_string()),
				..deployment
			},
			details,
		)
		.await;

	let (stored, _) = db_helpers::get_local_deployment_info(&setup.database, id)
		.await
		.unwrap();

	assert_eq!(
		stored.registry,
		DeploymentRegistry::Internal { repository_id }
	);
	assert_eq!(stored.current_live_digest.as_deref(), Some("sha256:abc"));

	let row = sqlx::query("SELECT registry, image_name FROM deployment WHERE id = $1")
		.bind(id)
		.fetch_one(&setup.database)
		.await
		.unwrap();
	assert_eq!(row.get::<Option<String>, _>("registry"), None);
	assert_eq!(row.get::<Option<String>, _>("image_name"), None);
}
