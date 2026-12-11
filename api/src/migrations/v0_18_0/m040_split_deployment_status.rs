//! Splits `deployment.status` into what the user asked for and what the runner
//! sees, so the two stop overwriting each other.
//!
//! - `should_run` is the intent. Only the API writes it, on create, start and stop.
//! - `observed_status` is what the runner last reported. Only the runner writes it, and it's reset
//!   to NULL when the deployment moves to another runner.
//!
//! `status` is dropped and `DEPLOYMENT_STATUS` is recreated with the public
//! values. Reads work the status out with `RESOLVE_DEPLOYMENT_STATUS`, from the
//! two and whether the runner is online. It can't be a generated column:
//! whether the runner is online changes with time, and lives on another table.
//!
//! The backfill compares `status::TEXT`, so a value this migration doesn't
//! expect maps to NULL instead of failing the cast. `created`, `pushed` and
//! `deleted` were never reported by a runner, so they become NULL too.

use crate::prelude::*;

#[macros::migration]
async fn migrate(
	connection: &mut DatabaseConnection,
	_config: &AppConfig,
) -> Result<(), ErrorType> {
	sqlx::query(
		r#"
		CREATE TYPE OBSERVED_DEPLOYMENT_STATUS AS ENUM(
			'deploying',
			'running',
			'crashing',
			'health_check_failing',
			'image_pull_failed',
			'invalid_architecture',
			'errored',
			'stopped'
		);
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER TABLE deployment
			ADD COLUMN should_run BOOLEAN,
			ADD COLUMN observed_status OBSERVED_DEPLOYMENT_STATUS;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		UPDATE
			deployment
		SET
			should_run = status::TEXT NOT IN ('stopped', 'deleted'),
			observed_status = CASE
				WHEN status::TEXT IN ('deploying', 'running', 'stopped', 'errored') THEN
					status::TEXT::OBSERVED_DEPLOYMENT_STATUS
				ELSE
					NULL
			END;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER TABLE deployment
			ALTER COLUMN should_run SET NOT NULL,
			DROP COLUMN status;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		DROP TYPE DEPLOYMENT_STATUS;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		CREATE TYPE DEPLOYMENT_STATUS AS ENUM(
			'deploying',
			'running',
			'crashing',
			'health_check_failing',
			'image_pull_failed',
			'invalid_architecture',
			'errored',
			'stopped',
			'stopping',
			'unreachable'
		);
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		CREATE FUNCTION IS_RUNNER_ONLINE(
			is_connected BOOLEAN,
			last_seen TIMESTAMPTZ
		) RETURNS BOOLEAN AS $$
			SELECT is_connected AND COALESCE(last_seen > NOW() - INTERVAL '120 seconds', FALSE);
		$$ LANGUAGE SQL STABLE;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		CREATE FUNCTION RESOLVE_DEPLOYMENT_STATUS(
			should_run BOOLEAN,
			observed_status OBSERVED_DEPLOYMENT_STATUS,
			is_connected BOOLEAN,
			last_seen TIMESTAMPTZ
		) RETURNS DEPLOYMENT_STATUS AS $$
			SELECT CASE
				WHEN NOT IS_RUNNER_ONLINE(is_connected, last_seen) THEN 'unreachable'
				WHEN NOT should_run AND COALESCE(observed_status, 'stopped') = 'stopped' THEN 'stopped'
				WHEN NOT should_run THEN 'stopping'
				WHEN COALESCE(observed_status, 'stopped') = 'stopped' THEN 'deploying'
				ELSE observed_status::TEXT::DEPLOYMENT_STATUS
			END;
		$$ LANGUAGE SQL STABLE;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	Ok(())
}
