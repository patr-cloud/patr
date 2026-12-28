use std::{
	collections::BTreeMap,
	sync::{Arc, Mutex},
};

use common::{
	db,
	prelude::*,
	runner::{controller, db_helpers},
};
use models::api::workspace::deployment::*;
use tokio::{sync::mpsc, task::JoinHandle};

use crate::mock_executor::*;

/// A runner's local database and a mock executor over an empty backend, with
/// no loop running. Tests reconcile a key directly with
/// [`TestSetup::reconcile`], or run the controller's loop with
/// [`TestSetup::spawn_controller`]. Each `setup()` is independent, so tests
/// can run in parallel.
pub struct TestSetup {
	pub database: sqlx::Pool<DatabaseType>,
	pub config: RunnerSettings<MockSettings>,
	pub executor: MockExecutor,
	pub mock_state: Arc<MockExecutorState>,
	/// Where [`TestSetup::reconcile`] sends statuses, and where
	/// [`TestSetup::sent_statuses`] reads them back from.
	statuses: (
		mpsc::UnboundedSender<(Uuid, ObservedDeploymentStatus)>,
		Mutex<mpsc::UnboundedReceiver<(Uuid, ObservedDeploymentStatus)>>,
	),
	_temp_dir: tempfile::TempDir,
}

/// A controller's loop running on a setup's database and backend.
pub struct Controller {
	/// Queues a key, as the WebSocket loop does.
	pub keys: mpsc::UnboundedSender<Key>,
	/// The statuses the controller sends upstream.
	pub statuses: mpsc::UnboundedReceiver<(Uuid, ObservedDeploymentStatus)>,
	/// The loop itself, which only ends with an error or when it is aborted.
	pub handle: JoinHandle<Result<!, RunnerError>>,
}

impl Controller {
	/// Every status the controller has sent since this was last called.
	pub fn sent_statuses(&mut self) -> Vec<(Uuid, ObservedDeploymentStatus)> {
		let mut sent = Vec::new();
		while let Ok(status) = self.statuses.try_recv() {
			sent.push(status);
		}
		sent
	}
}

/// The deployment every test starts from: it should run, and has nothing but
/// an image.
pub fn test_deployment(runner_id: Uuid) -> (Deployment, DeploymentRunningDetails) {
	(
		Deployment {
			name: "test-deployment".to_string(),
			registry: DeploymentRegistry::External {
				registry: "docker.io".to_string(),
				image_name: "nginx".to_string(),
			},
			image_tag: "latest".to_string(),
			status: DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying),
			should_run: true,
			runner: runner_id,
			current_live_digest: None,
			machine_type: Uuid::parse_str("b3cf3771fa394281bfdfeb2e65a061b6").unwrap(),
		},
		DeploymentRunningDetails {
			deploy_on_push: false,
			min_horizontal_scale: 1,
			max_horizontal_scale: 1,
			ports: BTreeMap::new(),
			environment_variables: BTreeMap::new(),
			startup_probe: None,
			liveness_probe: None,
			config_mounts: BTreeMap::new(),
			volumes: BTreeMap::new(),
		},
	)
}

/// Creates a fresh database in a temp dir and a mock executor over an empty
/// backend.
pub async fn setup() -> TestSetup {
	let temp_dir = tempfile::TempDir::new().expect("failed to create temp dir");
	let db_path = temp_dir.path().join("test.db");

	let config = RunnerSettings {
		instance: Instance::Cloud,
		workspace_id: Uuid::new_v4(),
		runner_id: Uuid::new_v4(),
		api_token: "test-token".parse().unwrap(),
		user_agent: "integration-tests/0.1.0".parse().unwrap(),
		environment: RunningEnvironment::Development,
		database: DatabaseConfig {
			file: db_path.to_string_lossy().to_string(),
			connection_limit: 5,
		},
		data: MockSettings::default(),
	};

	let database = db::connect(&config.database)
		.await
		.expect("failed to connect to test database");
	db::initialize(&database, &config.clone().into_base())
		.await
		.expect("failed to initialize test database");

	let mock_state = MockExecutorState::of(config.runner_id);
	let (statuses_sender, statuses_receiver) = mpsc::unbounded_channel();

	TestSetup {
		database,
		config,
		executor: MockExecutor {
			state: mock_state.clone(),
		},
		mock_state,
		statuses: (statuses_sender, Mutex::new(statuses_receiver)),
		_temp_dir: temp_dir,
	}
}

impl TestSetup {
	/// Reconciles one key against the mock backend, the way the controller's
	/// loop does.
	pub async fn reconcile(&self, key: Key) -> Result<ReconcileOutcome, RunnerError> {
		controller::reconcile(
			&self.executor,
			&self.config,
			&self.database,
			&self.statuses.0,
			key,
		)
		.await
	}

	/// Every status [`TestSetup::reconcile`] has sent since this was last
	/// called.
	pub fn sent_statuses(&self) -> Vec<(Uuid, ObservedDeploymentStatus)> {
		let mut receiver = self.statuses.1.lock().unwrap();
		let mut sent = Vec::new();
		while let Ok(status) = receiver.try_recv() {
			sent.push(status);
		}
		sent
	}

	/// Runs the controller's loop on this database and backend. Its first
	/// sweep is immediate.
	pub fn spawn_controller(&self) -> Controller {
		let (keys_sender, keys_receiver) = mpsc::unbounded_channel();
		let (statuses_sender, statuses_receiver) = mpsc::unbounded_channel();
		let handle = tokio::spawn(controller::run(
			self.config.clone(),
			self.executor.clone(),
			self.database.clone(),
			keys_receiver,
			statuses_sender,
		));
		Controller {
			keys: keys_sender,
			statuses: statuses_receiver,
			handle,
		}
	}

	/// Writes a deployment to the local database, replacing it if it exists.
	pub async fn upsert_deployment(
		&self,
		id: Uuid,
		deployment: Deployment,
		running_details: DeploymentRunningDetails,
	) {
		let mut connection = self
			.database
			.acquire()
			.await
			.expect("failed to acquire connection");
		db_helpers::upsert_deployment_in_database(
			&mut connection,
			WithId::new(id, deployment),
			running_details,
		)
		.await
		.expect("failed to upsert test deployment");
	}

	/// Marks a deployment as deleted in the local database, as a
	/// `DeploymentDeleted` message does.
	pub async fn mark_deployment_deleted(&self, id: Uuid) {
		let mut connection = self
			.database
			.acquire()
			.await
			.expect("failed to acquire connection");
		db_helpers::mark_deployment_deleted_in_database(&mut connection, id)
			.await
			.expect("failed to mark test deployment as deleted");
	}

	/// Inserts the test deployment, which should run, under a new ID.
	pub async fn create_test_deployment(&self) -> Uuid {
		let id = Uuid::new_v4();
		let (deployment, running_details) = test_deployment(self.config.runner_id);
		self.upsert_deployment(id, deployment, running_details)
			.await;
		id
	}

	/// Whether a deployment has a row in the local database, marked as deleted
	/// or not.
	pub async fn has_deployment_row(&self, id: Uuid) -> bool {
		sqlx::query("SELECT id FROM deployment WHERE id = $1")
			.bind(id)
			.fetch_optional(&self.database)
			.await
			.expect("failed to read the deployment")
			.is_some()
	}
}
