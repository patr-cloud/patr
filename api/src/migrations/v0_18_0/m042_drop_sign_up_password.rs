//! Drops the password hash from `user_to_sign_up`. The password is now sent
//! along with the OTP, once the user has proven that they own the email
//! address, so a pending sign-up never holds one.
//!
//! Sign-ups that are pending when this runs are kept. They ask for a password
//! along with the OTP, like any other.

use crate::prelude::*;

#[macros::migration]
async fn migrate(
	connection: &mut DatabaseConnection,
	_config: &AppConfig,
) -> Result<(), ErrorType> {
	sqlx::query(
		r#"
		ALTER TABLE user_to_sign_up
		DROP COLUMN password;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	Ok(())
}
