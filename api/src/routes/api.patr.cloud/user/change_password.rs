use argon2::{
	Algorithm,
	PasswordHash,
	PasswordHasher,
	PasswordVerifier,
	Version,
	password_hash::generate_salt,
};
use axum::http::StatusCode;
use models::api::user::*;
use totp_rs::{Algorithm as TotpAlgorithm, Builder, Secret};

use crate::{models::permissions, prelude::*};

pub async fn change_password(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: ChangePasswordPath,
				query: (),
				headers:
					ChangePasswordRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body:
					ChangePasswordRequestProcessed {
						current_password,
						new_password,
						mfa_otp,
					},
			},
		database,
		redis,
		client_ip: _,
		actor_data,
		state,
	}: AuthenticatedAppRequest<'_, ChangePasswordRequest>,
) -> Result<AppResponse<ChangePasswordRequest>, ErrorType> {
	info!("Changing user password");

	let row = query!(
		r#"
		SELECT
			password,
			mfa_secret
		FROM
			"user"
		WHERE
			id = $1;
		"#,
		actor_data.id
	)
	.fetch_one(&mut **database)
	.await?;

	let success = argon2::Argon2::new_with_secret(
		state.config.password_pepper.as_ref(),
		Algorithm::Argon2id,
		Version::V0x13,
		constants::HASHING_PARAMS,
	)
	.inspect_err(|err| {
		error!("Error creating Argon2 instance: {err}");
	})
	.map_err(ErrorType::server_error)?
	.verify_password(
		current_password.as_bytes(),
		&PasswordHash::new(&row.password).map_err(ErrorType::server_error)?,
	)
	.inspect_err(|err| {
		error!("Error verifying password: {err}");
	})
	.is_ok();

	if !success {
		return Err(ErrorType::InvalidPassword);
	}

	if current_password == new_password {
		return Err(ErrorType::InvalidPassword);
	}

	if let Some(mfa_secret) = row.mfa_secret {
		let Some(mfa_otp) = mfa_otp else {
			debug!("MFA required for userId `{}`", actor_data.id);
			return Err(ErrorType::MfaRequired);
		};

		let mfa_valid = Builder::new()
			.with_algorithm(TotpAlgorithm::SHA1)
			.with_digits(6)
			.with_skew(1)
			.with_step_duration(30)
			.with_secret(Secret::try_from_base32(mfa_secret).map_err(|err| {
				error!(
					"Unable to parse MFA secret for userId `{}`: {}",
					actor_data.id,
					err.to_string()
				);
				ErrorType::server_error(err)
			})?)
			.with_issuer(Some(state.config.server.totp_issuer()))
			.with_account_name(
				actor_data
					.actor
					.email()
					.ok_or(ErrorType::Unauthorized)?
					.to_string(),
			)
			.build()
			.inspect_err(|err| {
				error!(
					"Unable to parse TOTP for userId `{}`: {}",
					actor_data.id,
					err.to_string()
				);
			})
			.map_err(ErrorType::server_error)?
			.check_current(&mfa_otp)
			.is_some();

		if !mfa_valid {
			info!("MFA OTP invalid for userId `{}`", actor_data.id);
			return Err(ErrorType::MfaOtpInvalid);
		}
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
	.hash_password_with_salt(new_password.as_bytes(), &generate_salt())
	.inspect_err(|err| {
		error!("Error hashing password: `{}`", err);
	})
	.map_err(ErrorType::server_error)?
	.to_string();

	query!(
		r#"
		UPDATE
			"user"
		SET
			password = $1
		WHERE
			id = $2;
		"#,
		&hashed_password,
		actor_data.id,
	)
	.execute(&mut **database)
	.await?;

	trace!("Password updated for userId `{}`", actor_data.id);

	// Drop every other web login the user has — the password the attacker
	// used to mint them is now invalid for the refresh path. Keep the
	// caller's session so the success UX can land.
	query!(
		r#"
		DELETE FROM
			web_login
		WHERE
			user_id = $1 AND
			login_id != $2;
		"#,
		actor_data.id,
		actor_data.login_id,
	)
	.execute(&mut **database)
	.await?;

	permissions::mark_actor_stale(redis, &actor_data.id).await?;

	AppResponse::builder()
		.body(ChangePasswordResponse)
		.headers(())
		.status_code(StatusCode::ACCEPTED)
		.build()
		.into_result()
}
