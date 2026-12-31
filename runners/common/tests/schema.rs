use std::collections::{BTreeMap, BTreeSet};

use common::{db, prelude::*, runner::db_helpers};
use models::api::workspace::deployment::DeploymentRegistry;

/// A runner config around the database at `file`, for the migrations, which
/// take one.
fn settings(file: String) -> RunnerSettings<()> {
	RunnerSettings {
		instance: Instance::Cloud,
		workspace_id: Uuid::nil(),
		runner_id: Uuid::nil(),
		api_token: "test-token".parse().unwrap(),
		user_agent: "integration-tests/0.1.0".parse().unwrap(),
		environment: RunningEnvironment::Development,
		database: DatabaseConfig {
			file,
			connection_limit: 5,
		},
		data: (),
	}
}

/// A freshly initialized database in a temp directory, and its config.
async fn fresh_database() -> (
	sqlx::Pool<DatabaseType>,
	RunnerSettings<()>,
	tempfile::TempDir,
) {
	let temp_dir = tempfile::TempDir::new().unwrap();
	let db_path = temp_dir.path().join("test.db");

	let config = settings(db_path.to_string_lossy().to_string());

	let database = db::connect(&config.database).await.unwrap();
	db::initialize(&database, &config).await.unwrap();

	(database, config, temp_dir)
}

#[tokio::test]
async fn fresh_db_has_all_tables() {
	let (database, _config, _temp_dir) = fresh_database().await;

	let tables = sqlx::query("SELECT name FROM sqlite_schema WHERE type = 'table'")
		.fetch_all(&database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| row.get("name"))
		.collect::<Vec<String>>();

	let expected = [
		"meta_data",
		"migrations",
		"deployment",
		"deployment_environment_variable",
		"deployment_exposed_port",
		"deployment_config_mounts",
		"deployment_deploy_history",
		"deployment_volume",
		"managed_url",
		"secret",
	];

	for table in expected {
		assert!(
			tables.contains(&table.to_string()),
			"missing table: {table}"
		);
	}
}

#[tokio::test]
async fn named_constraint_violation_includes_constraint_name() {
	let (database, _config, _temp_dir) = fresh_database().await;

	// Try to insert a deployment that scales further than is allowed.
	let result = sqlx::query(
		r#"
		INSERT INTO deployment(
			id, name, registry, image_name, image_tag, should_run,
			min_horizontal_scale, max_horizontal_scale, deploy_on_push
		) VALUES (
			'test-id', 'test', 'docker.io', 'nginx', 'latest', 1,
			1, 300, 0
		)
		"#,
	)
	.execute(&database)
	.await;

	let err = result.unwrap_err().to_string();
	assert!(
		err.contains("deployment_chk_max_horizontal_scale_range"),
		"expected error to mention constraint name, got: {err}"
	);
}

/// A fresh database has never completed a resync, which is what keeps the
/// controller from starting on it.
#[tokio::test]
async fn fresh_db_has_no_last_resync() {
	let (database, _config, _temp_dir) = fresh_database().await;

	let last_resync = sqlx::query("SELECT value FROM meta_data WHERE id = 'last_resync'")
		.fetch_optional(&database)
		.await
		.unwrap();

	assert!(last_resync.is_none());
}

/// The `deployment_machine_type` table, and the only row it ever held, as they
/// were before `m009_remove_deployment_machine_type`.
const PRE_M009_DEPLOYMENT_MACHINE_TYPE: &str = r#"
	CREATE TABLE deployment_machine_type(
		id TEXT NOT NULL PRIMARY KEY,
		cpu_count INTEGER NOT NULL,
		memory_count INTEGER NOT NULL
	);
	INSERT INTO deployment_machine_type(id, cpu_count, memory_count)
	VALUES ('b3cf3771fa394281bfdfeb2e65a061b6', 1, 1024);
"#;

/// The `deployment` table as it was before `m007_deployment_should_run`.
const PRE_M007_DEPLOYMENT: &str = r#"
	CREATE TABLE deployment(
		id TEXT NOT NULL PRIMARY KEY,
		name TEXT NOT NULL,
		registry TEXT NOT NULL,
		image_name TEXT,
		repository_id TEXT,
		image_tag TEXT NOT NULL,
		status TEXT NOT NULL,
		min_horizontal_scale INTEGER NOT NULL,
		max_horizontal_scale INTEGER NOT NULL,
		machine_type TEXT NOT NULL,
		deploy_on_push BOOLEAN NOT NULL,
		startup_probe_port INTEGER,
		startup_probe_path TEXT,
		startup_probe_port_type TEXT
			CONSTRAINT deployment_chk_startup_probe_port_type_enum
			CHECK(startup_probe_port_type IN ('http')),
		liveness_probe_port INTEGER,
		liveness_probe_path TEXT,
		liveness_probe_port_type TEXT
			CONSTRAINT deployment_chk_liveness_probe_port_type_enum
			CHECK(liveness_probe_port_type IN ('http')),
		current_live_digest TEXT,
		deleted DATETIME,

		CONSTRAINT deployment_chk_registry_image_name_repository_id_exclusivity CHECK(
			(
				registry = 'registry.patr.cloud' AND
				repository_id IS NOT NULL AND
				image_name IS NULL
			) OR (
				registry != 'registry.patr.cloud' AND
				image_name IS NOT NULL AND
				repository_id IS NULL
			)
		),

		CONSTRAINT deployment_chk_status_enum CHECK(
			status IN (
				'created',
				'pushed',
				'deploying',
				'running',
				'stopped',
				'errored',
				'deleted'
			)
		),

		CONSTRAINT deployment_chk_min_horizontal_scale_range CHECK(
			min_horizontal_scale >= 0 AND
			min_horizontal_scale <= 256 AND
			min_horizontal_scale <= max_horizontal_scale
		),

		CONSTRAINT deployment_chk_max_horizontal_scale_range CHECK(
			max_horizontal_scale >= 0 AND
			max_horizontal_scale <= 256 AND
			max_horizontal_scale >= min_horizontal_scale
		),

		CONSTRAINT deployment_chk_image_name_nonempty
			CHECK(LENGTH(TRIM(image_name)) > 0),
		CONSTRAINT deployment_chk_image_tag_nonempty
			CHECK(LENGTH(TRIM(image_tag)) > 0),

		CONSTRAINT deployment_chk_startup_probe_cohesion CHECK(
			(
				startup_probe_port IS NULL AND
				startup_probe_path IS NULL AND
				startup_probe_port_type IS NULL
			) OR (
				startup_probe_port IS NOT NULL AND
				startup_probe_path IS NOT NULL AND
				startup_probe_port_type IS NOT NULL
			)
		),

		CONSTRAINT deployment_chk_liveness_probe_cohesion CHECK(
			(
				liveness_probe_port IS NULL AND
				liveness_probe_path IS NULL AND
				liveness_probe_port_type IS NULL
			) OR (
				liveness_probe_port IS NOT NULL AND
				liveness_probe_path IS NOT NULL AND
				liveness_probe_port_type IS NOT NULL
			)
		),

		FOREIGN KEY(machine_type) REFERENCES deployment_machine_type(id),
		FOREIGN KEY(id, startup_probe_port, startup_probe_port_type)
			REFERENCES deployment_exposed_port(deployment_id, port, port_type),
		FOREIGN KEY(id, liveness_probe_port, liveness_probe_port_type)
			REFERENCES deployment_exposed_port(deployment_id, port, port_type)
	);
"#;

/// The `CREATE` statement of the `deployment` table, with all whitespace
/// removed.
async fn deployment_table_sql(database: &sqlx::Pool<DatabaseType>) -> String {
	sqlx::query("SELECT sql FROM sqlite_schema WHERE type = 'table' AND name = 'deployment'")
		.fetch_one(database)
		.await
		.unwrap()
		.get::<String, _>("sql")
		.chars()
		.filter(|c| !c.is_whitespace())
		.collect()
}

/// Actually executes `m007_deployment_should_run`, against a database at the
/// schema before it that holds a deployment in every status, with rows in
/// every table that points at one. A fresh database marks every migration
/// applied without running it, so this rebuilds the old `deployment` table by
/// hand, fills it, un-marks the migration and the ones after it, and runs the
/// same initialization an upgraded runner does.
#[tokio::test]
async fn m007_migrates_a_populated_database() {
	let (database, config, _temp_dir) = fresh_database().await;

	for statement in [
		"DROP TABLE deployment",
		PRE_M009_DEPLOYMENT_MACHINE_TYPE,
		PRE_M007_DEPLOYMENT,
		"DELETE FROM migrations WHERE name = 'm007_deployment_should_run'",
		"DELETE FROM migrations WHERE name = 'm008_deployment_registry_nullable'",
		"DELETE FROM migrations WHERE name = 'm009_remove_deployment_machine_type'",
	] {
		sqlx::query(statement).execute(&database).await.unwrap();
	}

	let deployments = [
		"created",
		"pushed",
		"deploying",
		"running",
		"errored",
		"stopped",
		"deleted",
	]
	.map(|status| (status, Uuid::new_v4()));
	let [.., (_, running), _, (_, stopped), _] = deployments;
	let repository = Uuid::new_v4();
	let secret = Uuid::new_v4();
	let machine_type = Uuid::parse_str("b3cf3771fa394281bfdfeb2e65a061b6").unwrap();

	for (status, id) in deployments {
		// The stopped one is on Patr's registry, and was deleted too.
		let on_patr_registry = id == stopped;
		sqlx::query(
			r#"
			INSERT INTO deployment(
				id, name, registry, image_name, repository_id, image_tag, status,
				min_horizontal_scale, max_horizontal_scale, machine_type,
				deploy_on_push, current_live_digest, deleted
			) VALUES (
				$1, $2, $3, $4, $5, 'latest', $6, 1, 2, $7, 1, 'sha256:abc', $8
			)
			"#,
		)
		.bind(id)
		.bind(format!("deployment-{status}"))
		.bind(
			if on_patr_registry {
				"registry.patr.cloud"
			} else {
				"docker.io"
			},
		)
		.bind((!on_patr_registry).then_some("nginx"))
		.bind(on_patr_registry.then_some(repository))
		.bind(status)
		.bind(machine_type)
		.bind(on_patr_registry.then_some("2026-10-01T00:00:00Z"))
		.execute(&database)
		.await
		.unwrap();
	}

	// Rows in every table that points at the running deployment, and its
	// probe, which points back at one of them.
	for statement in [
		"INSERT INTO deployment_exposed_port(deployment_id, port, port_type) VALUES ($1, 80, 'http')",
		"UPDATE deployment SET startup_probe_port = 80, startup_probe_path = '/health', startup_probe_port_type = 'http' WHERE id = $1",
		"INSERT INTO deployment_environment_variable(deployment_id, name, value) VALUES ($1, 'PLAIN', 'value')",
		"INSERT INTO deployment_config_mounts(deployment_id, path, file) VALUES ($1, '/etc/app.conf', x'6b6579')",
		"INSERT INTO deployment_volume(deployment_id, path) VALUES ($1, '/data')",
		"INSERT INTO deployment_deploy_history(deployment_id, image_digest, registry, image_tag, image_name, created) VALUES ($1, 'sha256:abc', 'docker.io', 'latest', 'nginx', '2026-10-01T00:00:00Z')",
		"INSERT INTO managed_url(id, host, path, deployment_id, port) VALUES ('managed-url', 'app.example.com', '/', $1, 80)",
	] {
		sqlx::query(statement)
			.bind(running)
			.execute(&database)
			.await
			.unwrap();
	}
	sqlx::query(
		"INSERT INTO deployment_environment_variable(deployment_id, name, secret_id) VALUES ($1, 'SECRET', $2)",
	)
	.bind(running)
	.bind(secret)
	.execute(&database)
	.await
	.unwrap();
	sqlx::query("INSERT INTO secret(id, last_updated) VALUES ($1, '2026-10-01T00:00:00Z')")
		.bind(secret)
		.execute(&database)
		.await
		.unwrap();

	db::initialize(&database, &config)
		.await
		.expect("m007 must apply to a populated database");

	// Only a deployment that was stopped, or deleted, shouldn't run.
	let should_run = sqlx::query("SELECT id, should_run FROM deployment")
		.fetch_all(&database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| (row.get::<Uuid, _>("id"), row.get::<bool, _>("should_run")))
		.collect::<BTreeMap<_, _>>();
	assert_eq!(
		should_run,
		deployments
			.into_iter()
			.map(|(status, id)| (id, !["stopped", "deleted"].contains(&status)))
			.collect()
	);

	// The migrated table is exactly the fresh one, and the copy it was
	// rebuilt from is gone.
	let (fresh, _fresh_config, _fresh_dir) = fresh_database().await;
	assert_eq!(
		deployment_table_sql(&database).await,
		deployment_table_sql(&fresh).await
	);
	let leftovers = sqlx::query("SELECT name FROM sqlite_schema WHERE name = 'deployment_old'")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(leftovers.is_empty());

	// Everything else on the rows survived, but for the registry, which the
	// migration after this one cleared.
	let row = sqlx::query(
		"SELECT registry, repository_id, max_horizontal_scale, current_live_digest, deleted FROM deployment WHERE id = $1",
	)
	.bind(stopped)
	.fetch_one(&database)
	.await
	.unwrap();
	assert_eq!(row.get::<Option<String>, _>("registry"), None);
	assert_eq!(row.get::<Uuid, _>("repository_id"), repository);
	assert_eq!(row.get::<i64, _>("max_horizontal_scale"), 2);
	assert_eq!(row.get::<String, _>("current_live_digest"), "sha256:abc");
	assert_eq!(row.get::<String, _>("deleted"), "2026-10-01T00:00:00Z");

	for (table, expected) in [
		("deployment_exposed_port", 1),
		("deployment_environment_variable", 2),
		("deployment_config_mounts", 1),
		("deployment_volume", 1),
		("deployment_deploy_history", 1),
		("managed_url", 1),
		("secret", 1),
	] {
		let count = sqlx::query(sqlx::AssertSqlSafe(format!(
			"SELECT COUNT(*) AS count FROM {table}"
		)))
		.fetch_one(&database)
		.await
		.unwrap()
		.get::<i64, _>("count");
		assert_eq!(count, expected, "unexpected row count in {table}");
	}

	// Every row that pointed at a deployment still points at one, and new
	// ones are still checked.
	let violations = sqlx::query("PRAGMA foreign_key_check")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(violations.is_empty(), "foreign keys must still hold");
	let orphan = sqlx::query(
		"INSERT INTO deployment_volume(deployment_id, path) VALUES ('nothing', '/data')",
	)
	.execute(&database)
	.await;
	assert!(orphan.is_err(), "foreign keys must still be enforced");

	// And the runner reads the migrated deployment the way it reads any other.
	let (deployment, running_details) = db_helpers::get_local_deployment_info(&database, running)
		.await
		.unwrap();
	assert!(deployment.should_run);
	assert_eq!(running_details.startup_probe.unwrap().path, "/health");
	assert_eq!(running_details.environment_variables.len(), 2);
}

/// A migration that fails leaves the database as it was, the table it had
/// already rebuilt included, so the next start runs it again from the top.
#[tokio::test]
async fn m007_rolls_back_when_it_fails() {
	let (database, config, _temp_dir) = fresh_database().await;

	// The old table with a deployment and a row that points at it, and a
	// trigger that fails the migration at its very last write: recording that
	// it was applied.
	for statement in [
		"DROP TABLE deployment",
		PRE_M009_DEPLOYMENT_MACHINE_TYPE,
		PRE_M007_DEPLOYMENT,
		"DELETE FROM migrations WHERE name = 'm007_deployment_should_run'",
		"INSERT INTO deployment(id, name, registry, image_name, image_tag, status, min_horizontal_scale, max_horizontal_scale, machine_type, deploy_on_push) VALUES ('kept', 'kept', 'docker.io', 'nginx', 'latest', 'stopped', 1, 1, 'b3cf3771fa394281bfdfeb2e65a061b6', 0)",
		"INSERT INTO deployment_exposed_port(deployment_id, port, port_type) VALUES ('kept', 80, 'http')",
		"CREATE TRIGGER fail_m007 BEFORE INSERT ON migrations BEGIN SELECT RAISE(ABORT, 'disk full'); END",
	] {
		sqlx::query(statement).execute(&database).await.unwrap();
	}

	db::initialize(&database, &config)
		.await
		.expect_err("the migration can't be recorded");

	let status = sqlx::query("SELECT status FROM deployment WHERE id = 'kept'")
		.fetch_one(&database)
		.await
		.unwrap()
		.get::<String, _>("status");
	assert_eq!(status, "stopped");
	let leftovers = sqlx::query("SELECT name FROM sqlite_schema WHERE name = 'deployment_old'")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(leftovers.is_empty());

	// With whatever failed it out of the way, it applies.
	sqlx::query("DROP TRIGGER fail_m007")
		.execute(&database)
		.await
		.unwrap();
	db::initialize(&database, &config)
		.await
		.expect("m007 must apply once it can be recorded");

	let should_run = sqlx::query("SELECT should_run FROM deployment WHERE id = 'kept'")
		.fetch_one(&database)
		.await
		.unwrap()
		.get::<bool, _>("should_run");
	assert!(!should_run);
	let violations = sqlx::query("PRAGMA foreign_key_check")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(violations.is_empty(), "foreign keys must still hold");
}

/// The `deployment` table as it was before `m008_deployment_registry_nullable`.
const PRE_M008_DEPLOYMENT: &str = r#"
	CREATE TABLE deployment(
		id TEXT NOT NULL PRIMARY KEY,
		name TEXT NOT NULL,
		registry TEXT NOT NULL,
		image_name TEXT,
		repository_id TEXT,
		image_tag TEXT NOT NULL,
		should_run BOOLEAN NOT NULL,
		min_horizontal_scale INTEGER NOT NULL,
		max_horizontal_scale INTEGER NOT NULL,
		machine_type TEXT NOT NULL,
		deploy_on_push BOOLEAN NOT NULL,
		startup_probe_port INTEGER,
		startup_probe_path TEXT,
		startup_probe_port_type TEXT
			CONSTRAINT deployment_chk_startup_probe_port_type_enum
			CHECK(startup_probe_port_type IN ('http')),
		liveness_probe_port INTEGER,
		liveness_probe_path TEXT,
		liveness_probe_port_type TEXT
			CONSTRAINT deployment_chk_liveness_probe_port_type_enum
			CHECK(liveness_probe_port_type IN ('http')),
		current_live_digest TEXT,
		deleted DATETIME,

		CONSTRAINT deployment_chk_registry_image_name_repository_id_exclusivity CHECK(
			(
				registry = 'registry.patr.cloud' AND
				repository_id IS NOT NULL AND
				image_name IS NULL
			) OR (
				registry != 'registry.patr.cloud' AND
				image_name IS NOT NULL AND
				repository_id IS NULL
			)
		),

		CONSTRAINT deployment_chk_min_horizontal_scale_range CHECK(
			min_horizontal_scale >= 0 AND
			min_horizontal_scale <= 256 AND
			min_horizontal_scale <= max_horizontal_scale
		),

		CONSTRAINT deployment_chk_max_horizontal_scale_range CHECK(
			max_horizontal_scale >= 0 AND
			max_horizontal_scale <= 256 AND
			max_horizontal_scale >= min_horizontal_scale
		),

		CONSTRAINT deployment_chk_image_name_nonempty
			CHECK(LENGTH(TRIM(image_name)) > 0),
		CONSTRAINT deployment_chk_image_tag_nonempty
			CHECK(LENGTH(TRIM(image_tag)) > 0),

		CONSTRAINT deployment_chk_startup_probe_cohesion CHECK(
			(
				startup_probe_port IS NULL AND
				startup_probe_path IS NULL AND
				startup_probe_port_type IS NULL
			) OR (
				startup_probe_port IS NOT NULL AND
				startup_probe_path IS NOT NULL AND
				startup_probe_port_type IS NOT NULL
			)
		),

		CONSTRAINT deployment_chk_liveness_probe_cohesion CHECK(
			(
				liveness_probe_port IS NULL AND
				liveness_probe_path IS NULL AND
				liveness_probe_port_type IS NULL
			) OR (
				liveness_probe_port IS NOT NULL AND
				liveness_probe_path IS NOT NULL AND
				liveness_probe_port_type IS NOT NULL
			)
		),

		FOREIGN KEY(machine_type) REFERENCES deployment_machine_type(id),
		FOREIGN KEY(id, startup_probe_port, startup_probe_port_type)
			REFERENCES deployment_exposed_port(deployment_id, port, port_type),
		FOREIGN KEY(id, liveness_probe_port, liveness_probe_port_type)
			REFERENCES deployment_exposed_port(deployment_id, port, port_type)
	);
"#;

/// Every row of `table`, with each column as the SQL literal of what it holds,
/// so a value that changed its type reads as changed too.
async fn table_rows(
	database: &sqlx::Pool<DatabaseType>,
	table: &str,
) -> BTreeSet<BTreeMap<String, String>> {
	let columns = sqlx::query("SELECT name FROM pragma_table_info($1)")
		.bind(table)
		.fetch_all(database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| row.get::<String, _>("name"))
		.collect::<Vec<_>>();
	let literals = columns
		.iter()
		.map(|column| format!("quote({column}) AS {column}"))
		.collect::<Vec<_>>()
		.join(", ");

	sqlx::query(sqlx::AssertSqlSafe(format!(
		"SELECT {literals} FROM {table}"
	)))
	.fetch_all(database)
	.await
	.unwrap()
	.into_iter()
	.map(|row| {
		columns
			.iter()
			.map(|column| (column.clone(), row.get::<String, _>(column.as_str())))
			.collect()
	})
	.collect()
}

/// Actually executes `m008_deployment_registry_nullable`, against a database
/// at the schema before it, built the way `m007_migrates_a_populated_database`
/// builds its own. It holds deployments on Patr's registry and on external
/// ones, running, stopped and deleted, with rows in every table that points at
/// one.
#[tokio::test]
async fn m008_migrates_a_populated_database() {
	let (database, config, _temp_dir) = fresh_database().await;

	for statement in [
		"DROP TABLE deployment",
		PRE_M009_DEPLOYMENT_MACHINE_TYPE,
		PRE_M008_DEPLOYMENT,
		"DELETE FROM migrations WHERE name = 'm008_deployment_registry_nullable'",
		"DELETE FROM migrations WHERE name = 'm009_remove_deployment_machine_type'",
	] {
		sqlx::query(statement).execute(&database).await.unwrap();
	}

	let internal = Uuid::new_v4();
	let internal_deleted = Uuid::new_v4();
	let external = Uuid::new_v4();
	let external_deleted = Uuid::new_v4();
	// An external registry whose host only starts like Patr's.
	let lookalike = Uuid::new_v4();
	let repository = Uuid::new_v4();
	let secret = Uuid::new_v4();
	let machine_type = Uuid::parse_str("b3cf3771fa394281bfdfeb2e65a061b6").unwrap();

	for (id, registry, image_name, image_tag, should_run, deleted) in [
		(internal, "registry.patr.cloud", None, "latest", true, None),
		(
			internal_deleted,
			"registry.patr.cloud",
			None,
			"stable",
			false,
			Some("2026-10-01T00:00:00Z"),
		),
		(
			external,
			"docker.io",
			Some("library/nginx"),
			"1.10",
			true,
			None,
		),
		(
			external_deleted,
			"ghcr.io",
			Some("org/app"),
			"v2",
			false,
			Some("2026-10-02T00:00:00Z"),
		),
		(
			lookalike,
			"registry.patr.cloud:5000",
			Some("team/app"),
			"latest",
			true,
			None,
		),
	] {
		// Only a deployment on Patr's registry has a repository, and a digest
		// that is live.
		let on_patr_registry = image_name.is_none();
		sqlx::query(
			r#"
			INSERT INTO deployment(
				id, name, registry, image_name, repository_id, image_tag, should_run,
				min_horizontal_scale, max_horizontal_scale, machine_type,
				deploy_on_push, current_live_digest, deleted
			) VALUES (
				$1, $2, $3, $4, $5, $6, $7, 1, 2, $8, 1, $9, $10
			)
			"#,
		)
		.bind(id)
		.bind(format!("deployment-{id}"))
		.bind(registry)
		.bind(image_name)
		.bind(on_patr_registry.then_some(repository))
		.bind(image_tag)
		.bind(should_run)
		.bind(machine_type)
		.bind(on_patr_registry.then_some("sha256:abc"))
		.bind(deleted)
		.execute(&database)
		.await
		.unwrap();
	}

	// Rows in every table that points at the deployment on Patr's registry but
	// the deploy history, and its probe, which points back at one of them.
	for statement in [
		"INSERT INTO deployment_exposed_port(deployment_id, port, port_type) VALUES ($1, 80, 'http')",
		"UPDATE deployment SET startup_probe_port = 80, startup_probe_path = '/health', startup_probe_port_type = 'http' WHERE id = $1",
		"INSERT INTO deployment_environment_variable(deployment_id, name, value) VALUES ($1, 'PLAIN', 'value')",
		"INSERT INTO deployment_config_mounts(deployment_id, path, file) VALUES ($1, '/etc/app.conf', x'6b6579')",
		"INSERT INTO deployment_volume(deployment_id, path) VALUES ($1, '/data')",
		"INSERT INTO managed_url(id, host, path, deployment_id, port) VALUES ('managed-url', 'app.example.com', '/', $1, 80)",
	] {
		sqlx::query(statement)
			.bind(internal)
			.execute(&database)
			.await
			.unwrap();
	}
	sqlx::query(
		"INSERT INTO deployment_environment_variable(deployment_id, name, secret_id) VALUES ($1, 'SECRET', $2)",
	)
	.bind(internal)
	.bind(secret)
	.execute(&database)
	.await
	.unwrap();
	sqlx::query("INSERT INTO secret(id, last_updated) VALUES ($1, '2026-10-01T00:00:00Z')")
		.bind(secret)
		.execute(&database)
		.await
		.unwrap();
	// The deploy history holds an image by its registry and its name, which
	// only an external deployment has.
	sqlx::query(
		"INSERT INTO deployment_deploy_history(deployment_id, image_digest, registry, image_tag, image_name, created) VALUES ($1, 'sha256:abc', 'docker.io', '1.10', 'library/nginx', '2026-10-01T00:00:00Z')",
	)
	.bind(external)
	.execute(&database)
	.await
	.unwrap();
	// What a deleted deployment still has, until the backend is rid of it.
	sqlx::query("INSERT INTO deployment_volume(deployment_id, path) VALUES ($1, '/data')")
		.bind(internal_deleted)
		.execute(&database)
		.await
		.unwrap();

	let tables = [
		"deployment",
		"deployment_exposed_port",
		"deployment_environment_variable",
		"deployment_config_mounts",
		"deployment_volume",
		"deployment_deploy_history",
		"managed_url",
		"secret",
	];
	let mut before = BTreeMap::new();
	for table in tables {
		before.insert(table, table_rows(&database, table).await);
	}

	db::initialize(&database, &config)
		.await
		.expect("m008 must apply to a populated database");

	// A deployment on Patr's registry has no registry anymore, and nothing
	// else in the database changed, but for the machine type, which the
	// migration after this one dropped.
	let mut expected = before;
	expected.insert(
		"deployment",
		expected["deployment"]
			.iter()
			.cloned()
			.map(|mut row| {
				if row["registry"] == "'registry.patr.cloud'" {
					row.insert("registry".to_string(), "NULL".to_string());
				}
				row.remove("machine_type");
				row
			})
			.collect(),
	);
	for table in tables {
		assert_eq!(
			table_rows(&database, table).await,
			expected[table],
			"unexpected rows in {table}"
		);
	}
	let registries = sqlx::query("SELECT id, registry FROM deployment")
		.fetch_all(&database)
		.await
		.unwrap()
		.into_iter()
		.map(|row| {
			(
				row.get::<Uuid, _>("id"),
				row.get::<Option<String>, _>("registry"),
			)
		})
		.collect::<BTreeMap<_, _>>();
	assert_eq!(
		registries,
		[
			(internal, None),
			(internal_deleted, None),
			(external, Some("docker.io".to_string())),
			(external_deleted, Some("ghcr.io".to_string())),
			(lookalike, Some("registry.patr.cloud:5000".to_string())),
		]
		.into()
	);

	// The migrated table is exactly the fresh one, and the copy it was
	// rebuilt from is gone.
	let (fresh, _fresh_config, _fresh_dir) = fresh_database().await;
	assert_eq!(
		deployment_table_sql(&database).await,
		deployment_table_sql(&fresh).await
	);
	let leftovers = sqlx::query("SELECT name FROM sqlite_schema WHERE name = 'deployment_old'")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(leftovers.is_empty());

	// Every row that pointed at a deployment still points at one, and new
	// ones are still checked.
	let violations = sqlx::query("PRAGMA foreign_key_check")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(violations.is_empty(), "foreign keys must still hold");
	let orphan = sqlx::query(
		"INSERT INTO deployment_volume(deployment_id, path) VALUES ('nothing', '/data')",
	)
	.execute(&database)
	.await;
	assert!(orphan.is_err(), "foreign keys must still be enforced");

	// And the runner reads the migrated deployments the way it reads any
	// other.
	let (deployment, running_details) = db_helpers::get_local_deployment_info(&database, internal)
		.await
		.unwrap();
	assert_eq!(
		deployment.registry,
		DeploymentRegistry::Internal {
			repository_id: repository
		}
	);
	assert_eq!(
		deployment.current_live_digest.as_deref(),
		Some("sha256:abc")
	);
	assert_eq!(running_details.startup_probe.unwrap().path, "/health");
	assert_eq!(running_details.environment_variables.len(), 2);
	let (deployment, _) = db_helpers::get_local_deployment_info(&database, external)
		.await
		.unwrap();
	assert_eq!(
		deployment.registry,
		DeploymentRegistry::External {
			registry: "docker.io".to_string(),
			image_name: "library/nginx".to_string(),
		}
	);
	assert_eq!(deployment.image_tag, "1.10");
	for deleted in [internal_deleted, external_deleted] {
		assert!(matches!(
			db_helpers::get_local_deployment_info(&database, deleted).await,
			Err(RunnerError::UpstreamServerError(
				ErrorType::ResourceDoesNotExist
			))
		));
	}

	// The next start has nothing left to migrate.
	db::initialize(&database, &config).await.unwrap();
	assert_eq!(
		table_rows(&database, "deployment").await,
		expected["deployment"]
	);
}

/// What `m007_rolls_back_when_it_fails` checks, for
/// `m008_deployment_registry_nullable`.
#[tokio::test]
async fn m008_rolls_back_when_it_fails() {
	let (database, config, _temp_dir) = fresh_database().await;

	for statement in [
		"DROP TABLE deployment",
		PRE_M009_DEPLOYMENT_MACHINE_TYPE,
		PRE_M008_DEPLOYMENT,
		"DELETE FROM migrations WHERE name = 'm008_deployment_registry_nullable'",
		"INSERT INTO deployment(id, name, registry, repository_id, image_tag, should_run, min_horizontal_scale, max_horizontal_scale, machine_type, deploy_on_push) VALUES ('kept', 'kept', 'registry.patr.cloud', 'repository', 'latest', 1, 1, 1, 'b3cf3771fa394281bfdfeb2e65a061b6', 0)",
		"INSERT INTO deployment_exposed_port(deployment_id, port, port_type) VALUES ('kept', 80, 'http')",
		"CREATE TRIGGER fail_m008 BEFORE INSERT ON migrations BEGIN SELECT RAISE(ABORT, 'disk full'); END",
	] {
		sqlx::query(statement).execute(&database).await.unwrap();
	}
	let before = deployment_table_sql(&database).await;

	db::initialize(&database, &config)
		.await
		.expect_err("the migration can't be recorded");

	assert_eq!(deployment_table_sql(&database).await, before);
	let registry = sqlx::query("SELECT registry FROM deployment WHERE id = 'kept'")
		.fetch_one(&database)
		.await
		.unwrap()
		.get::<Option<String>, _>("registry");
	assert_eq!(registry.as_deref(), Some("registry.patr.cloud"));
	let leftovers = sqlx::query("SELECT name FROM sqlite_schema WHERE name = 'deployment_old'")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(leftovers.is_empty());

	// With whatever failed it out of the way, it applies.
	sqlx::query("DROP TRIGGER fail_m008")
		.execute(&database)
		.await
		.unwrap();
	db::initialize(&database, &config)
		.await
		.expect("m008 must apply once it can be recorded");

	let registry = sqlx::query("SELECT registry FROM deployment WHERE id = 'kept'")
		.fetch_one(&database)
		.await
		.unwrap()
		.get::<Option<String>, _>("registry");
	assert_eq!(registry, None);
	let violations = sqlx::query("PRAGMA foreign_key_check")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(violations.is_empty(), "foreign keys must still hold");
}

/// The `deployment` table as it was before
/// `m009_remove_deployment_machine_type`.
const PRE_M009_DEPLOYMENT: &str = r#"
	CREATE TABLE deployment(
		id TEXT NOT NULL PRIMARY KEY,
		name TEXT NOT NULL,
		registry TEXT,
		image_name TEXT,
		repository_id TEXT,
		image_tag TEXT NOT NULL,
		should_run BOOLEAN NOT NULL,
		min_horizontal_scale INTEGER NOT NULL,
		max_horizontal_scale INTEGER NOT NULL,
		machine_type TEXT NOT NULL,
		deploy_on_push BOOLEAN NOT NULL,
		startup_probe_port INTEGER,
		startup_probe_path TEXT,
		startup_probe_port_type TEXT
			CONSTRAINT deployment_chk_startup_probe_port_type_enum
			CHECK(startup_probe_port_type IN ('http')),
		liveness_probe_port INTEGER,
		liveness_probe_path TEXT,
		liveness_probe_port_type TEXT
			CONSTRAINT deployment_chk_liveness_probe_port_type_enum
			CHECK(liveness_probe_port_type IN ('http')),
		current_live_digest TEXT,
		deleted DATETIME,

		CONSTRAINT deployment_chk_registry_image_name_repository_id_exclusivity CHECK(
			(
				registry IS NULL AND
				image_name IS NULL AND
				repository_id IS NOT NULL
			) OR (
				registry IS NOT NULL AND
				image_name IS NOT NULL AND
				repository_id IS NULL
			)
		),

		CONSTRAINT deployment_chk_min_horizontal_scale_range CHECK(
			min_horizontal_scale >= 0 AND
			min_horizontal_scale <= 256 AND
			min_horizontal_scale <= max_horizontal_scale
		),

		CONSTRAINT deployment_chk_max_horizontal_scale_range CHECK(
			max_horizontal_scale >= 0 AND
			max_horizontal_scale <= 256 AND
			max_horizontal_scale >= min_horizontal_scale
		),

		CONSTRAINT deployment_chk_image_name_nonempty
			CHECK(LENGTH(TRIM(image_name)) > 0),
		CONSTRAINT deployment_chk_image_tag_nonempty
			CHECK(LENGTH(TRIM(image_tag)) > 0),

		CONSTRAINT deployment_chk_startup_probe_cohesion CHECK(
			(
				startup_probe_port IS NULL AND
				startup_probe_path IS NULL AND
				startup_probe_port_type IS NULL
			) OR (
				startup_probe_port IS NOT NULL AND
				startup_probe_path IS NOT NULL AND
				startup_probe_port_type IS NOT NULL
			)
		),

		CONSTRAINT deployment_chk_liveness_probe_cohesion CHECK(
			(
				liveness_probe_port IS NULL AND
				liveness_probe_path IS NULL AND
				liveness_probe_port_type IS NULL
			) OR (
				liveness_probe_port IS NOT NULL AND
				liveness_probe_path IS NOT NULL AND
				liveness_probe_port_type IS NOT NULL
			)
		),

		FOREIGN KEY(machine_type) REFERENCES deployment_machine_type(id),
		FOREIGN KEY(id, startup_probe_port, startup_probe_port_type)
			REFERENCES deployment_exposed_port(deployment_id, port, port_type),
		FOREIGN KEY(id, liveness_probe_port, liveness_probe_port_type)
			REFERENCES deployment_exposed_port(deployment_id, port, port_type)
	);
"#;

/// Actually executes `m009_remove_deployment_machine_type`, against a database
/// at the schema before it, built the way `m007_migrates_a_populated_database`
/// builds its own. It holds a running deployment on Patr's registry and a
/// deleted one on an external registry, with rows in every table that points at
/// one.
#[tokio::test]
async fn m009_migrates_a_populated_database() {
	let (database, config, _temp_dir) = fresh_database().await;

	for statement in [
		"DROP TABLE deployment",
		PRE_M009_DEPLOYMENT_MACHINE_TYPE,
		PRE_M009_DEPLOYMENT,
		"DELETE FROM migrations WHERE name = 'm009_remove_deployment_machine_type'",
	] {
		sqlx::query(statement).execute(&database).await.unwrap();
	}

	let internal = Uuid::new_v4();
	let external_deleted = Uuid::new_v4();
	let repository = Uuid::new_v4();
	let secret = Uuid::new_v4();
	let machine_type = Uuid::parse_str("b3cf3771fa394281bfdfeb2e65a061b6").unwrap();

	sqlx::query(
		r#"
		INSERT INTO deployment(
			id, name, repository_id, image_tag, should_run,
			min_horizontal_scale, max_horizontal_scale, machine_type,
			deploy_on_push, current_live_digest
		) VALUES (
			$1, 'internal', $2, 'latest', 1, 1, 2, $3, 1, 'sha256:abc'
		)
		"#,
	)
	.bind(internal)
	.bind(repository)
	.bind(machine_type)
	.execute(&database)
	.await
	.unwrap();
	sqlx::query(
		r#"
		INSERT INTO deployment(
			id, name, registry, image_name, image_tag, should_run,
			min_horizontal_scale, max_horizontal_scale, machine_type,
			deploy_on_push, deleted
		) VALUES (
			$1, 'external', 'docker.io', 'library/nginx', '1.10', 0, 3, 4, $2, 0,
			'2026-10-01T00:00:00Z'
		)
		"#,
	)
	.bind(external_deleted)
	.bind(machine_type)
	.execute(&database)
	.await
	.unwrap();

	// Rows in every table that points at a deployment, and both probes, which
	// point back at one of them.
	for statement in [
		"INSERT INTO deployment_exposed_port(deployment_id, port, port_type) VALUES ($1, 80, 'http'), ($1, 81, 'http')",
		"UPDATE deployment SET startup_probe_port = 80, startup_probe_path = '/startup', startup_probe_port_type = 'http', liveness_probe_port = 81, liveness_probe_path = '/liveness', liveness_probe_port_type = 'http' WHERE id = $1",
		"INSERT INTO deployment_environment_variable(deployment_id, name, value) VALUES ($1, 'PLAIN', 'value')",
		"INSERT INTO deployment_config_mounts(deployment_id, path, file) VALUES ($1, '/etc/app.conf', x'6b6579')",
		"INSERT INTO deployment_volume(deployment_id, path) VALUES ($1, '/data')",
		"INSERT INTO deployment_deploy_history(deployment_id, image_digest, registry, image_tag, image_name, created) VALUES ($1, 'sha256:abc', 'docker.io', 'latest', 'nginx', '2026-10-01T00:00:00Z')",
		"INSERT INTO managed_url(id, host, path, deployment_id, port) VALUES ('managed-url', 'app.example.com', '/', $1, 80)",
	] {
		sqlx::query(statement)
			.bind(internal)
			.execute(&database)
			.await
			.unwrap();
	}
	sqlx::query(
		"INSERT INTO deployment_environment_variable(deployment_id, name, secret_id) VALUES ($1, 'SECRET', $2)",
	)
	.bind(internal)
	.bind(secret)
	.execute(&database)
	.await
	.unwrap();
	sqlx::query("INSERT INTO secret(id, last_updated) VALUES ($1, '2026-10-01T00:00:00Z')")
		.bind(secret)
		.execute(&database)
		.await
		.unwrap();

	let tables = [
		"deployment",
		"deployment_exposed_port",
		"deployment_environment_variable",
		"deployment_config_mounts",
		"deployment_volume",
		"deployment_deploy_history",
		"managed_url",
		"secret",
	];
	let mut expected = BTreeMap::new();
	for table in tables {
		expected.insert(table, table_rows(&database, table).await);
	}

	db::initialize(&database, &config)
		.await
		.expect("m009 must apply to a populated database");

	// A deployment has no machine type anymore, and nothing else in the
	// database changed.
	expected.insert(
		"deployment",
		expected["deployment"]
			.iter()
			.cloned()
			.map(|mut row| {
				row.remove("machine_type");
				row
			})
			.collect(),
	);
	for table in tables {
		assert_eq!(
			table_rows(&database, table).await,
			expected[table],
			"unexpected rows in {table}"
		);
	}

	// The migrated table is exactly the fresh one, and both the copy it was
	// rebuilt from and the machine types are gone.
	let (fresh, _fresh_config, _fresh_dir) = fresh_database().await;
	assert_eq!(
		deployment_table_sql(&database).await,
		deployment_table_sql(&fresh).await
	);
	let leftovers = sqlx::query(
		"SELECT name FROM sqlite_schema WHERE name IN ('deployment_old', 'deployment_machine_type')",
	)
	.fetch_all(&database)
	.await
	.unwrap();
	assert!(leftovers.is_empty());

	// Every row that pointed at a deployment still points at one, and new
	// ones are still checked.
	let violations = sqlx::query("PRAGMA foreign_key_check")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(violations.is_empty(), "foreign keys must still hold");
	let orphan = sqlx::query(
		"INSERT INTO deployment_volume(deployment_id, path) VALUES ('nothing', '/data')",
	)
	.execute(&database)
	.await;
	assert!(orphan.is_err(), "foreign keys must still be enforced");

	// And the runner reads the migrated deployment the way it reads any other.
	let (deployment, running_details) = db_helpers::get_local_deployment_info(&database, internal)
		.await
		.unwrap();
	assert_eq!(
		deployment.current_live_digest.as_deref(),
		Some("sha256:abc")
	);
	assert_eq!(running_details.startup_probe.unwrap().path, "/startup");
	assert_eq!(running_details.liveness_probe.unwrap().path, "/liveness");
	assert_eq!(running_details.environment_variables.len(), 2);
}

/// What `m007_rolls_back_when_it_fails` checks, for
/// `m009_remove_deployment_machine_type`.
#[tokio::test]
async fn m009_rolls_back_when_it_fails() {
	let (database, config, _temp_dir) = fresh_database().await;

	for statement in [
		"DROP TABLE deployment",
		PRE_M009_DEPLOYMENT_MACHINE_TYPE,
		PRE_M009_DEPLOYMENT,
		"DELETE FROM migrations WHERE name = 'm009_remove_deployment_machine_type'",
		"INSERT INTO deployment(id, name, repository_id, image_tag, should_run, min_horizontal_scale, max_horizontal_scale, machine_type, deploy_on_push) VALUES ('kept', 'kept', 'repository', 'latest', 1, 1, 1, 'b3cf3771fa394281bfdfeb2e65a061b6', 0)",
		"INSERT INTO deployment_exposed_port(deployment_id, port, port_type) VALUES ('kept', 80, 'http')",
		"CREATE TRIGGER fail_m009 BEFORE INSERT ON migrations BEGIN SELECT RAISE(ABORT, 'disk full'); END",
	] {
		sqlx::query(statement).execute(&database).await.unwrap();
	}
	let table = deployment_table_sql(&database).await;
	let deployments = table_rows(&database, "deployment").await;
	let machine_types = table_rows(&database, "deployment_machine_type").await;
	assert_eq!(machine_types.len(), 1);

	db::initialize(&database, &config)
		.await
		.expect_err("the migration can't be recorded");

	assert_eq!(deployment_table_sql(&database).await, table);
	assert_eq!(table_rows(&database, "deployment").await, deployments);
	assert_eq!(
		table_rows(&database, "deployment_machine_type").await,
		machine_types
	);
	let leftovers = sqlx::query("SELECT name FROM sqlite_schema WHERE name = 'deployment_old'")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(leftovers.is_empty());

	// With whatever failed it out of the way, it applies.
	sqlx::query("DROP TRIGGER fail_m009")
		.execute(&database)
		.await
		.unwrap();
	db::initialize(&database, &config)
		.await
		.expect("m009 must apply once it can be recorded");

	let kept = sqlx::query("SELECT name FROM deployment WHERE id = 'kept'")
		.fetch_one(&database)
		.await
		.unwrap()
		.get::<String, _>("name");
	assert_eq!(kept, "kept");
	let leftovers =
		sqlx::query("SELECT name FROM sqlite_schema WHERE name = 'deployment_machine_type'")
			.fetch_all(&database)
			.await
			.unwrap();
	assert!(leftovers.is_empty());
	let violations = sqlx::query("PRAGMA foreign_key_check")
		.fetch_all(&database)
		.await
		.unwrap();
	assert!(violations.is_empty(), "foreign keys must still hold");
}

/// A deployment has either a repository, or a registry and an image name, and
/// Patr's registry isn't written as a registry.
#[tokio::test]
async fn deployment_has_a_repository_or_a_registry_and_an_image_name() {
	let (database, _config, _temp_dir) = fresh_database().await;

	for (registry, image_name, repository_id, allowed) in [
		(None, None, Some("repository"), true),
		(Some("docker.io"), Some("nginx"), None, true),
		(None, None, None, false),
		(Some("docker.io"), None, None, false),
		(None, Some("nginx"), None, false),
		(Some("docker.io"), Some("nginx"), Some("repository"), false),
		(Some("registry.patr.cloud"), None, Some("repository"), false),
	] {
		let result = sqlx::query(
			r#"
			INSERT INTO deployment(
				id, name, registry, image_name, repository_id, image_tag, should_run,
				min_horizontal_scale, max_horizontal_scale, deploy_on_push
			) VALUES (
				$1, 'test', $2, $3, $4, 'latest', 1,
				1, 1, 0
			)
			"#,
		)
		.bind(Uuid::new_v4())
		.bind(registry)
		.bind(image_name)
		.bind(repository_id)
		.execute(&database)
		.await;

		match result {
			Ok(_) => assert!(
				allowed,
				"{registry:?}, {image_name:?} and {repository_id:?} must be refused"
			),
			Err(err) => {
				let err = err.to_string();
				assert!(
					!allowed &&
						err.contains(
							"deployment_chk_registry_image_name_repository_id_exclusivity"
						),
					"{registry:?}, {image_name:?} and {repository_id:?} failed with: {err}"
				);
			}
		}
	}
}
