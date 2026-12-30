//! Removes machine types. Drops `deployment.machine_type`, along with its
//! foreign key, and then the `deployment_machine_type` table.

use crate::prelude::*;

#[macros::migration]
async fn migrate(
	connection: &mut DatabaseConnection,
	_config: &AppConfig,
) -> Result<(), ErrorType> {
	sqlx::query(
		r#"
		ALTER TABLE deployment
		DROP COLUMN machine_type;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		DROP TABLE deployment_machine_type;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	Ok(())
}
