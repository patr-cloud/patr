//! Stops marking a deployment on Patr's own registry with the host
//! `registry.patr.cloud`. `deployment.registry` is now `NULL` for those, and
//! holds a host only for an external registry.
//!
//! - The column becomes nullable and loses its default.
//! - Every deployment on Patr's own registry gets `NULL`.
//! - `deployment_chk_repository_id_is_valid` is rewritten around `NULL`: a deployment has either a
//!   repository, or a registry and an image name.

use crate::prelude::*;

#[macros::migration]
async fn migrate(
	connection: &mut DatabaseConnection,
	_config: &AppConfig,
) -> Result<(), ErrorType> {
	sqlx::query(
		r#"
		ALTER TABLE deployment
		DROP CONSTRAINT deployment_chk_repository_id_is_valid;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER TABLE deployment
			ALTER COLUMN registry DROP NOT NULL,
			ALTER COLUMN registry DROP DEFAULT;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		UPDATE
			deployment
		SET
			registry = NULL
		WHERE
			registry = 'registry.patr.cloud';
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER TABLE deployment
			ADD CONSTRAINT deployment_chk_repository_id_is_valid CHECK(
				(
					registry IS NULL AND
					image_name IS NULL AND
					repository_id IS NOT NULL
				) OR (
					registry IS NOT NULL AND
					image_name IS NOT NULL AND
					repository_id IS NULL
				)
			);
		"#,
	)
	.execute(&mut *connection)
	.await?;

	Ok(())
}
