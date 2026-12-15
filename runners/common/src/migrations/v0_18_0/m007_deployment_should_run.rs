//! Replaces `deployment.status` with `should_run`. The database holds what the
//! API wants of a deployment, and no longer what the runner last saw of it.
//!
//! A deployment that was `stopped` (or `deleted`) shouldn't run, and every
//! other status should, which is how the API split its own column.
//!
//! SQLite can't drop a column that a `CHECK` constraint names, so the table is
//! recreated. Every other deployment table has a foreign key onto it, and
//! `PRAGMA foreign_keys = OFF` is a no-op inside the transaction the migration
//! runner wraps this in, so the foreign keys are deferred to the commit
//! instead. The order is load-bearing: dropping the table breaks every row
//! that points at it, and only inserting the rows back into a table of the
//! same name settles them again. Copying into a new table and renaming it
//! afterwards would fail at the commit.

use crate::prelude::*;

/// Recreate `deployment` with `should_run` in place of `status`.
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
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		INSERT INTO deployment(
			id, name, registry, image_name, repository_id, image_tag, should_run,
			min_horizontal_scale, max_horizontal_scale, machine_type,
			deploy_on_push, startup_probe_port, startup_probe_path,
			startup_probe_port_type, liveness_probe_port, liveness_probe_path,
			liveness_probe_port_type, current_live_digest, deleted
		)
		SELECT
			id, name, registry, image_name, repository_id, image_tag,
			status NOT IN ('stopped', 'deleted'),
			min_horizontal_scale, max_horizontal_scale, machine_type,
			deploy_on_push, startup_probe_port, startup_probe_path,
			startup_probe_port_type, liveness_probe_port, liveness_probe_path,
			liveness_probe_port_type, current_live_digest, deleted
		FROM
			deployment_old;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query("DROP TABLE deployment_old;")
		.execute(&mut *connection)
		.await?;

	Ok(())
}
