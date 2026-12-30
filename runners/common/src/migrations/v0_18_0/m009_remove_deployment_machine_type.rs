//! Drops `deployment.machine_type` and the `deployment_machine_type` table it
//! pointed at. Machine types are gone from the API.
//!
//! SQLite can't drop a column that a foreign key names, so the table is
//! recreated, the way `m007_deployment_should_run` does it and for the reasons
//! given there: the foreign keys are deferred to the commit, and the rows go
//! back into a table of the same name.

use crate::prelude::*;

/// Recreate `deployment` without `machine_type`, and drop
/// `deployment_machine_type`.
#[macros::migration]
async fn migrate(
	connection: &mut DatabaseConnection,
	_config: &RunnerSettings<()>,
) -> Result<(), sqlx::Error> {
	// Turns itself off again when the transaction ends.
	sqlx::query("PRAGMA defer_foreign_keys = ON;")
		.execute(&mut *connection)
		.await?;

	sqlx::query(
		r#"
		CREATE TABLE deployment_old AS
		SELECT
			*
		FROM
			deployment;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query("DROP TABLE deployment;")
		.execute(&mut *connection)
		.await?;

	sqlx::query(
		r#"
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

			FOREIGN KEY(id, startup_probe_port, startup_probe_port_type)
				REFERENCES deployment_exposed_port(deployment_id, port, port_type),
			FOREIGN KEY(id, liveness_probe_port, liveness_probe_port_type)
				REFERENCES deployment_exposed_port(deployment_id, port, port_type)
		);
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		INSERT INTO deployment(
			id, name, registry, image_name, repository_id, image_tag, should_run,
			min_horizontal_scale, max_horizontal_scale, deploy_on_push,
			startup_probe_port, startup_probe_path, startup_probe_port_type,
			liveness_probe_port, liveness_probe_path, liveness_probe_port_type,
			current_live_digest, deleted
		)
		SELECT
			id, name, registry, image_name, repository_id, image_tag, should_run,
			min_horizontal_scale, max_horizontal_scale, deploy_on_push,
			startup_probe_port, startup_probe_path, startup_probe_port_type,
			liveness_probe_port, liveness_probe_path, liveness_probe_port_type,
			current_live_digest, deleted
		FROM
			deployment_old;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query("DROP TABLE deployment_old;")
		.execute(&mut *connection)
		.await?;

	sqlx::query("DROP TABLE deployment_machine_type;")
		.execute(&mut *connection)
		.await?;

	Ok(())
}
