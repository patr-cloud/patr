use apalis::prelude::*;
use apalis_cron::Tick;

use crate::prelude::*;

/// The cron job that deletes pending sign-ups and password resets whose OTP has
/// expired, and resets the attempts of the ones that are still pending. The
/// attempts carry over to the next OTP, so without this, a few wrong ones would
/// lock an address out of signing up, or a user out of resetting their password,
/// for good.
pub async fn cleanup_expired_otps(_: Tick, data: Data<AppState>) -> Result<(), WorkerError> {
	info!("Cleaning up expired OTPs...");

	let deleted = query!(
		r#"
		DELETE FROM
			user_to_sign_up
		WHERE
			otp_expiry <= NOW();
		"#
	)
	.execute(&data.database)
	.await
	.map_err(|err| WorkerStateError::InvalidState(err.to_string()))?
	.rows_affected();

	query!(
		r#"
		UPDATE
			user_to_sign_up
		SET
			sign_up_attempts = 0;
		"#
	)
	.execute(&data.database)
	.await
	.map_err(|err| WorkerStateError::InvalidState(err.to_string()))?;

	info!("Deleted {deleted} expired sign-up(s)");

	query!(
		r#"
		UPDATE
			"user"
		SET
			password_reset_token = NULL,
			password_reset_token_expiry = NULL
		WHERE
			password_reset_token_expiry <= NOW();
		"#
	)
	.execute(&data.database)
	.await
	.map_err(|err| WorkerStateError::InvalidState(err.to_string()))?;

	query!(
		r#"
		UPDATE
			"user"
		SET
			password_reset_attempts = NULL
		WHERE
			password_reset_attempts IS NOT NULL;
		"#
	)
	.execute(&data.database)
	.await
	.map_err(|err| WorkerStateError::InvalidState(err.to_string()))?;

	Ok(())
}
