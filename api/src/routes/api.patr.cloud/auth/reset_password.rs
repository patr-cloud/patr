use argon2::{
	Algorithm,
	PasswordHash,
	PasswordHasher,
	PasswordVerifier,
	Version,
	password_hash::generate_salt,
};
use axum::http::StatusCode;
use models::api::auth::*;

use crate::{models::permissions, prelude::*};

pub async fn reset_password(
	AppRequest {
		request:
			ProcessedApiRequest {
				path: ResetPasswordPath,
				query: (),
				headers: ResetPasswordRequestHeaders { user_agent: _ },
				body:
					ResetPasswordRequestProcessed {
						email,
						verification_token,
						password,
						cf_turnstile_token,
					},
			},
		database,
		redis,
		client_ip,
		state,
	}: AppRequest<'_, ResetPasswordRequest>,
) -> Result<AppResponse<ResetPasswordRequest>, ErrorType> {
	cfg_if! {
		if #[cfg(feature = "cloud")] {
			use crate::utils::cloudflare::validate_turnstile_token;

			trace!("Validating Cloudflare Turnstile token");
			let cf_turnstile_response = validate_turnstile_token(
				&state.config.cloudflare.turnstile_secret,
				&cf_turnstile_token,
				client_ip,
			)
			.await
			.inspect_err(|err| {
				error!("Error verifying Cloudflare Turnstile token: `{}`", err);
			})?;

			if !cf_turnstile_response.success {
				return Err(ErrorType::TurnstileVerificationFailed);
			}

			if !cfg!(debug_assertions) && &cf_turnstile_response.action != "reset-password" {
				return Err(ErrorType::TurnstileVerificationActionMismatch);
			}
		} else {
			// No cloudflare turnstile token in non-cloud environment
			let _ = (cf_turnstile_token, client_ip);
		}
	}

	info!("Resetting password for user: `{email}`");

	let user_data = query!(
		r#"
		SELECT
			"user".id
		FROM
			"user"
		WHERE
			"user".email = $1::CITEXT;
		"#,
		&email,
	)
	.fetch_optional(&mut **database)
	.await?
	.ok_or(ErrorType::UserNotFound)?;

	// Counted and checked in one statement, so that parallel guesses can't all
	// pass on the same count. On the pool, because a wrong token rolls the
	// request transaction back, which would undo the count. The attempts are
	// NULL until the first one.
	let Some(password_reset_token) = query!(
		r#"
		UPDATE
			"user"
		SET
			password_reset_attempts = COALESCE(password_reset_attempts, 0) + 1
		WHERE
			id = $1 AND
			password_reset_token_expiry > NOW() AND
			COALESCE(password_reset_attempts, 0) < $2
		RETURNING
			password_reset_token;
		"#,
		user_data.id,
		constants::MAX_PASSWORD_RESET_ATTEMPTS,
	)
	.fetch_optional(&state.database)
	.await?
	.and_then(|row| row.password_reset_token) else {
		debug!("No unexpired password reset token with attempts left");
		return Err(ErrorType::InvalidPasswordResetToken);
	};

	let success = argon2::Argon2::new_with_secret(
		state.config.password_pepper.as_ref(),
		Algorithm::Argon2id,
		Version::V0x13,
		constants::HASHING_PARAMS,
	)
	.inspect_err(|err| {
		error!("Error creating Argon2: `{}`", err);
	})
	.map_err(ErrorType::server_error)?
	.verify_password(
		verification_token.as_bytes(),
		&PasswordHash::new(&password_reset_token).map_err(ErrorType::server_error)?,
	)
	.inspect_err(|err| {
		info!("Error verifying token: `{}`", err);
	})
	.is_ok();

	if !success {
		return Err(ErrorType::InvalidPasswordResetToken);
	}

	let hashed_password = argon2::Argon2::new_with_secret(
		state.config.password_pepper.as_ref(),
		Algorithm::Argon2id,
		Version::V0x13,
		constants::HASHING_PARAMS,
	)
	.inspect_err(|err| {
		error!("Error creating Argon2: `{}`", err);
	})
	.map_err(ErrorType::server_error)?
	.hash_password_with_salt(password.as_bytes(), &generate_salt())
	.inspect_err(|err| {
		error!("Error hashing password: `{}`", err);
	})
	.map_err(ErrorType::server_error)?
	.to_string();

	// Update the password and consume the reset token in one statement so the
	// same OTP can't be replayed within its TTL.
	query!(
		r#"
		UPDATE
			"user"
		SET
			password = $1,
			password_reset_token = NULL,
			password_reset_token_expiry = NULL,
			password_reset_attempts = NULL
		WHERE
			id = $2;
		"#,
		hashed_password,
		user_data.id
	)
	.execute(&mut **database)
	.await?;

	// Reset has no caller session, so drop every web login the user had.
	query!(
		r#"
		DELETE FROM
			web_login
		WHERE
			user_id = $1;
		"#,
		user_data.id,
	)
	.execute(&mut **database)
	.await?;

	permissions::mark_actor_stale(redis, &user_data.id).await?;

	AppResponse::builder()
		.body(ResetPasswordResponse)
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
