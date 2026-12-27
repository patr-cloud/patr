//! One reconcile at a time, called directly: what it applies, what it reports
//! and what it hands the executor.

use common::runner::{controller::spec_hash, db_helpers};
use sha2::{Digest as _, Sha256};

use crate::prelude::*;

/// How many times a deployment was applied.
fn upserts(setup: &TestSetup, id: Uuid) -> usize {
	setup
		.mock_state
		.call_count(|c| *c == ExecutorCall::Upsert(id))
}

/// Every key survives a round trip through its `patr.owner` label, and the
/// label has the documented shape.
#[test]
fn key_labels_round_trip() {
	let id = Uuid::new_v4();
	for (key, label) in [
		(Key::Deployment(id), format!("deployment/{id}")),
		(Key::System, "system".to_string()),
	] {
		assert_eq!(key.to_string(), label);
		assert_eq!(label.parse::<Key>().unwrap(), key);
	}
}

/// Labels that aren't a key don't parse, so their objects are left alone.
#[test]
fn key_rejects_malformed_labels() {
	let id = Uuid::new_v4();
	for label in [
		String::new(),
		"deployment".to_string(),
		"deployment/".to_string(),
		"deployment/not-a-uuid".to_string(),
		format!("deployment:{id}"),
		format!("managedUrl/{id}"),
		"system/extra".to_string(),
		"System".to_string(),
	] {
		assert!(label.parse::<Key>().is_err(), "`{label}` parsed as a key");
	}
}

/// `System` sorts first, so it goes first among keys that are due together.
#[test]
fn system_sorts_before_every_deployment() {
	assert!(Key::System < Key::Deployment(Uuid::nil()));
}

/// The first reconcile applies a deployment and reports it as deploying. After
/// that nothing is applied, and every reconcile reports what it observes, the
/// same status as last time included.
#[tokio::test]
async fn applies_once_and_reports_every_time() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;

	let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert!(matches!(progress, ReconcileOutcome::RequeueAfter(_)));
	assert_eq!(upserts(&setup, id), 1);
	// What the backend has right after the apply, not a guess.
	assert_eq!(
		setup.sent_statuses(),
		[(id, ObservedDeploymentStatus::Running)]
	);

	for _ in 0..3 {
		let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();
		assert_eq!(progress, ReconcileOutcome::Done);
		assert_eq!(
			setup.sent_statuses(),
			[(id, ObservedDeploymentStatus::Running)]
		);
	}
	assert_eq!(upserts(&setup, id), 1);
}

/// A deployment that reads as deploying is pending, so it is looked at again
/// without waiting for an event or a sweep.
#[tokio::test]
async fn a_deploying_deployment_is_pending() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup
		.mock_state
		.statuses
		.lock()
		.unwrap()
		.insert(id, ObservedDeploymentStatus::Deploying);
	setup.sent_statuses();

	let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(
		progress,
		ReconcileOutcome::RequeueAfter(Duration::from_secs(5))
	);
	assert_eq!(
		setup.sent_statuses(),
		[(id, ObservedDeploymentStatus::Deploying)]
	);
	assert_eq!(upserts(&setup, id), 1);
}

/// Stopping and starting are the same upsert with a different spec. Nothing is
/// ever deleted, and each apply reports what the backend has right after it.
#[tokio::test]
async fn stopping_and_starting_go_through_the_same_upsert() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let (running, details) = test_deployment(setup.config.runner_id);
	let stopped = Deployment {
		should_run: false,
		..running.clone()
	};
	setup
		.upsert_deployment(id, running.clone(), details.clone())
		.await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.sent_statuses();

	// Stop
	setup.upsert_deployment(id, stopped, details.clone()).await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 2);
	assert!(!setup.mock_state.held(id).unwrap().should_run);
	assert_eq!(
		setup.sent_statuses(),
		[(id, ObservedDeploymentStatus::Stopped)]
	);

	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(
		setup.sent_statuses(),
		[(id, ObservedDeploymentStatus::Stopped)]
	);

	// Start
	setup.upsert_deployment(id, running, details).await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 3);
	assert!(setup.mock_state.held(id).unwrap().should_run);
	assert_eq!(
		setup.sent_statuses(),
		[(id, ObservedDeploymentStatus::Running)]
	);

	assert!(
		!setup
			.mock_state
			.has_call(|c| *c == ExecutorCall::Delete(id))
	);
}

/// Anything the spec is built from re-applies the deployment when it changes:
/// the deployment itself, its running details, and the version of a secret it
/// uses, which is how a rotation that was missed while disconnected still
/// reaches it.
#[tokio::test]
async fn a_changed_input_reapplies() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let secret_id = Uuid::new_v4();
	let (mut deployment, mut details) = test_deployment(setup.config.runner_id);
	details.environment_variables.insert(
		"API_KEY".to_string(),
		EnvironmentVariableValue::Secret {
			from_secret: secret_id,
		},
	);
	let set_secret_version = async |last_updated: time::OffsetDateTime| {
		let mut connection = setup.database.acquire().await.unwrap();
		db_helpers::upsert_secret_in_database(&mut connection, secret_id, last_updated)
			.await
			.unwrap();
	};
	set_secret_version(time::OffsetDateTime::UNIX_EPOCH).await;
	setup
		.upsert_deployment(id, deployment.clone(), details.clone())
		.await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 1);

	deployment.image_tag = "v2".to_string();
	setup
		.upsert_deployment(id, deployment.clone(), details.clone())
		.await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 2);

	details.min_horizontal_scale = 0;
	setup.upsert_deployment(id, deployment, details).await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 3);

	set_secret_version(time::OffsetDateTime::now_utc()).await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 4);

	// And with nothing changed, nothing is applied.
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 4);
}

/// The runner's own settings are part of every spec, so changing them
/// re-applies what depends on them.
#[tokio::test]
async fn a_settings_change_reapplies() {
	let mut setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(upserts(&setup, id), 1);

	setup.config.data.region = "somewhere-else".to_string();
	setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(upserts(&setup, id), 2);
}

/// A deployment the backend holds without a spec hash isn't fully applied,
/// whatever it is running, so it is applied again.
#[tokio::test]
async fn a_deployment_without_a_hash_is_applied() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup.mock_state.hold(id);

	setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(upserts(&setup, id), 1);
	assert!(setup.mock_state.held(id).unwrap().spec_hash.is_some());
}

/// The exact bytes that are hashed for a fixed deployment.
///
/// Anything that changes them (a renamed field, a new one, a different order)
/// changes every deployment's spec hash, which re-applies every deployment on
/// every runner. If this test fails, that is what the change does. Either
/// avoid it, or bump `SPEC_VERSION` on purpose and update this.
const HASHED_SPEC: &str = concat!(
	r#"[{"name":"pinned","registryType":"external","registry":"docker.io","#,
	r#""imageName":"nginx","imageTag":"1.27","#,
	r#""status":"unknown","shouldRun":true,"runner":"00000000000000000000000000000000","#,
	r#""machineType":"b3cf3771fa394281bfdfeb2e65a061b6","currentLiveDigest":"sha256:abc"},"#,
	r#"{"deployOnPush":true,"minHorizontalScale":1,"maxHorizontalScale":2,"#,
	r#""ports":{"8080":"http"},"#,
	r#""environmentVariables":{"API_KEY":{"fromSecret":"5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e"},"#,
	r#""PLAIN":"value"},"startupProbe":{"port":8080,"path":"/health"},"#,
	r#""configMounts":{"/etc/app.conf":"a2V5"},"volumes":{"/data":{}}},"#,
	r#"{"5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e":"1970-01-01 00:00:00.0 +00:00:00"},"#,
	r#"{"region":"here"},1]"#,
);

#[tokio::test]
async fn the_hashed_spec_is_pinned() {
	let mut setup = setup().await;
	setup.config.data.region = "here".to_string();
	let id = Uuid::parse_str("d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0d0").unwrap();
	let secret_id = Uuid::parse_str("5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e5e").unwrap();

	let mut connection = setup.database.acquire().await.unwrap();
	db_helpers::upsert_secret_in_database(
		&mut connection,
		secret_id,
		time::OffsetDateTime::UNIX_EPOCH,
	)
	.await
	.unwrap();
	drop(connection);
	setup
		.upsert_deployment(
			id,
			Deployment {
				name: "pinned".to_string(),
				registry: DeploymentRegistry::External {
					registry: "docker.io".to_string(),
					image_name: "nginx".to_string(),
				},
				image_tag: "1.27".to_string(),
				status: DeploymentStatus::Observed(ObservedDeploymentStatus::Running),
				should_run: true,
				runner: setup.config.runner_id,
				current_live_digest: Some("sha256:abc".to_string()),
				machine_type: Uuid::parse_str("b3cf3771fa394281bfdfeb2e65a061b6").unwrap(),
			},
			DeploymentRunningDetails {
				deploy_on_push: true,
				min_horizontal_scale: 1,
				max_horizontal_scale: 2,
				ports: [(StringifiedU16::new(8080), ExposedPortType::Http)].into(),
				environment_variables: [
					(
						"PLAIN".to_string(),
						EnvironmentVariableValue::String("value".to_string()),
					),
					(
						"API_KEY".to_string(),
						EnvironmentVariableValue::Secret {
							from_secret: secret_id,
						},
					),
				]
				.into(),
				startup_probe: Some(DeploymentProbe {
					port: 8080,
					path: "/health".to_string(),
				}),
				liveness_probe: None,
				config_mounts: [(
					"/etc/app.conf".to_string(),
					Base64String::from(b"key".to_vec()),
				)]
				.into(),
				volumes: [("/data".to_string(), VolumeConfig {})].into(),
			},
		)
		.await;

	// What is hashed, to read when it differs.
	let (deployment, running_details) = db_helpers::get_local_deployment_info(&setup.database, id)
		.await
		.unwrap();
	let secrets = db_helpers::get_local_secret_versions(&setup.database, id)
		.await
		.unwrap();
	let inputs = (
		&deployment,
		&running_details,
		&secrets,
		&setup.config.data,
		constants::SPEC_VERSION,
	);
	assert_eq!(serde_json::to_string(&inputs).unwrap(), HASHED_SPEC);

	// And the hash the executor is handed is the hash of exactly those bytes.
	let hash = Sha256::digest(HASHED_SPEC)
		.iter()
		.map(|byte| format!("{byte:02x}"))
		.collect::<String>();
	assert_eq!(spec_hash(&inputs).unwrap(), hash);
	setup.reconcile(Key::Deployment(id)).await.unwrap();
	assert_eq!(setup.mock_state.held(id).unwrap().spec_hash, Some(hash));
}

/// `System` hands the executor every route there is: a default URL for each of
/// a deployment's ports, and every managed URL. A managed URL change, a port
/// change and a stop each show up as a new table, and a deleted deployment's
/// routes are gone from it.
#[tokio::test]
async fn system_is_handed_the_whole_route_table() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let managed_url_id = Uuid::new_v4();
	let (deployment, mut details) = test_deployment(setup.config.runner_id);
	details
		.ports
		.insert(StringifiedU16::new(8080), ExposedPortType::Http);
	setup
		.upsert_deployment(id, deployment.clone(), details.clone())
		.await;

	let routes = async || {
		setup.reconcile(Key::System).await.unwrap();
		setup.mock_state.last_routes().unwrap()
	};
	let set_managed_url = async |path: &str, port: u16| {
		let mut connection = setup.database.acquire().await.unwrap();
		db_helpers::upsert_managed_url_in_database(
			&mut connection,
			managed_url_id,
			"app.example.com",
			path,
			id,
			port,
		)
		.await
		.unwrap();
	};
	let default_url = |port: u16, should_run: bool| Route {
		host: RouteHost::Default,
		path: "/".to_string(),
		deployment_id: id,
		port,
		should_run,
	};
	let managed_url = |path: &str, port: u16, should_run: bool| Route {
		host: RouteHost::Managed("app.example.com".to_string()),
		path: path.to_string(),
		deployment_id: id,
		port,
		should_run,
	};

	assert_eq!(routes().await, [default_url(8080, true)]);

	// A managed URL is added, then changed.
	set_managed_url("/", 8080).await;
	assert_eq!(
		routes().await,
		[default_url(8080, true), managed_url("/", 8080, true)]
	);
	set_managed_url("/api", 8080).await;
	assert_eq!(
		routes().await,
		[default_url(8080, true), managed_url("/api", 8080, true)]
	);

	// The deployment's ports change.
	details.ports = [
		(StringifiedU16::new(9090), ExposedPortType::Http),
		(StringifiedU16::new(9091), ExposedPortType::Http),
	]
	.into();
	setup
		.upsert_deployment(id, deployment.clone(), details.clone())
		.await;
	set_managed_url("/api", 9090).await;
	assert_eq!(
		routes().await,
		[
			default_url(9090, true),
			default_url(9091, true),
			managed_url("/api", 9090, true)
		]
	);

	// It is stopped: its routes stay, and say so.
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
	assert_eq!(
		routes().await,
		[
			default_url(9090, false),
			default_url(9091, false),
			managed_url("/api", 9090, false)
		]
	);

	// It is deleted: its routes are gone, before anything of it is removed.
	setup.mark_deployment_deleted(id).await;
	assert_eq!(routes().await, []);

	// No deployment's reconcile had a part in any of that.
	assert!(
		!setup
			.mock_state
			.has_call(|c| matches!(c, ExecutorCall::Upsert(_) | ExecutorCall::Observe(_)))
	);
}

/// A deleted deployment that the backend holds nothing of only has rows to
/// remove, and they all go, the probe that points back at its port included.
#[tokio::test]
async fn a_deleted_deployment_with_nothing_on_the_backend_loses_its_rows() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let (deployment, mut details) = test_deployment(setup.config.runner_id);
	details
		.ports
		.insert(StringifiedU16::new(80), ExposedPortType::Http);
	details.startup_probe = Some(DeploymentProbe {
		port: 80,
		path: "/health".to_string(),
	});
	details.environment_variables.insert(
		"KEY".to_string(),
		EnvironmentVariableValue::String("value".to_string()),
	);
	details.config_mounts.insert(
		"/etc/app.conf".to_string(),
		Base64String::from(b"key".to_vec()),
	);
	details.volumes.insert("/data".to_string(), VolumeConfig {});
	setup.upsert_deployment(id, deployment, details).await;
	let mut connection = setup.database.acquire().await.unwrap();
	db_helpers::upsert_managed_url_in_database(
		&mut connection,
		Uuid::new_v4(),
		"app.example.com",
		"/",
		id,
		80,
	)
	.await
	.unwrap();
	drop(connection);

	setup.mark_deployment_deleted(id).await;
	assert!(setup.has_deployment_row(id).await);
	let progress = setup.reconcile(Key::Deployment(id)).await.unwrap();

	assert_eq!(progress, ReconcileOutcome::Done);
	assert!(!setup.has_deployment_row(id).await);
	for table in [
		"deployment_exposed_port",
		"deployment_environment_variable",
		"deployment_config_mounts",
		"deployment_volume",
		"managed_url",
	] {
		let rows = sqlx::query(sqlx::AssertSqlSafe(format!(
			"SELECT 1 FROM {table} WHERE deployment_id = $1"
		)))
		.bind(id)
		.fetch_all(&setup.database)
		.await
		.unwrap();
		assert!(rows.is_empty(), "rows left in {table}");
	}
	assert_eq!(setup.sent_statuses(), []);
	assert!(
		!setup
			.mock_state
			.has_call(|c| matches!(c, ExecutorCall::Upsert(_) | ExecutorCall::Delete(_)))
	);
}
