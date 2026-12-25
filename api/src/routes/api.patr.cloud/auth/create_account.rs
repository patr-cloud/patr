use std::ops::{Add, Sub};

use argon2::{Algorithm, PasswordHasher, Version, password_hash::generate_salt};
use axum::http::StatusCode;
use models::api::auth::*;
use rand::RngExt;
use time::OffsetDateTime;

use crate::prelude::*;
#[cfg(feature = "cloud")]
use crate::utils::cloudflare::validate_turnstile_token;

/// The handler to start a sign-up. Emails an OTP to the address, and stores the
/// sign-up until it's completed with that OTP. A sign-up that is already pending
/// for the address is replaced.
pub async fn create_account(
	AppRequest {
		request:
			ProcessedApiRequest {
				path: CreateAccountPath,
				query: (),
				headers: CreateAccountRequestHeaders { user_agent: _ },
				body:
					CreateAccountRequestProcessed {
						email,
						first_name,
						last_name,
						cf_turnstile_token,
					},
			},
		database,
		redis: _,
		client_ip,
		mut state,
	}: AppRequest<'_, CreateAccountRequest>,
) -> Result<AppResponse<CreateAccountRequest>, ErrorType> {
	cfg_if! {
		if #[cfg(feature = "cloud")] {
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

			if !cfg!(debug_assertions) && &cf_turnstile_response.action != "sign-up" {
				return Err(ErrorType::TurnstileVerificationActionMismatch);
			}
		} else {
			// No cloudflare turnstile token in non-cloud environment
			let _ = (cf_turnstile_token, client_ip);
		}
	}

	if !super::is_sign_up_allowed(database, &state.config, &email).await? {
		return Err(ErrorType::InviteRequired);
	}

	info!("Creating account");

	trace!("Checking if the email is available");
	let is_email_taken = query!(
		r#"
		SELECT
			id
		FROM
			"user"
		WHERE
			email = $1::CITEXT;
		"#,
		&email,
	)
	.fetch_optional(&mut **database)
	.await?
	.is_some();

	if is_email_taken {
		return Err(ErrorType::EmailUnavailable);
	}

	let now = OffsetDateTime::now_utc();
	let otp = format!("{:06}", rand::rng().random_range(constants::OTP_RANGE));
	let hashed_otp = argon2::Argon2::new_with_secret(
		state.config.password_pepper.as_ref(),
		Algorithm::Argon2id,
		Version::V0x13,
		constants::HASHING_PARAMS,
	)
	.inspect_err(|err| {
		error!("Error creating Argon2: `{}`", err);
	})
	.map_err(ErrorType::server_error)?
	.hash_password_with_salt(otp.as_bytes(), &generate_salt())
	.inspect_err(|err| {
		error!("Error hashing OTP: `{}`", err);
	})
	.map_err(ErrorType::server_error)?
	.to_string();
	let otp_expiry = now.add(constants::OTP_VALIDITY);

	// The attempts are left alone, or signing up again would hand out another
	// set of guesses. An OTP that was only just sent is kept, along with its
	// expiry. That's decided here rather than by a query beforehand, so that
	// two sign-ups at the same time can't both send one.
	let is_otp_replaced = query!(
		r#"
		INSERT INTO
			user_to_sign_up(
				email,
				first_name,
				last_name,

				otp_hash,
				otp_expiry,
				sign_up_attempts
			)
		VALUES
			(
				$1,
				$2,
				$3,

				$4,
				$5,
				0
			)
		ON CONFLICT
			(email)
		DO UPDATE SET
			email = EXCLUDED.email,
			first_name = EXCLUDED.first_name,
			last_name = EXCLUDED.last_name,
			otp_hash = CASE
				WHEN user_to_sign_up.otp_expiry > $6 THEN user_to_sign_up.otp_hash
				ELSE EXCLUDED.otp_hash
			END,
			otp_expiry = CASE
				WHEN user_to_sign_up.otp_expiry > $6 THEN user_to_sign_up.otp_expiry
				ELSE EXCLUDED.otp_expiry
			END
		RETURNING
			otp_hash = $4 AS "is_otp_replaced!";
		"#,
		&email,
		&first_name,
		&last_name,
		hashed_otp,
		otp_expiry,
		otp_expiry.sub(constants::SIGN_UP_OTP_COOLDOWN),
	)
	.fetch_one(&mut **database)
	.await
	.inspect_err(|err| {
		error!("Error inserting into user_to_sign_up: `{}`", err);
	})?
	.is_otp_replaced;

	trace!("User to sign up inserted into the database");

	if is_otp_replaced {
		state
			.worker
			.send_email(
				email.to_string(),
				UserSignUpEmail {
					first_name: first_name.to_string(),
					email: email.to_string(),
					otp,
					otp_expiry: constants::OTP_VALIDITY.to_string(),
				},
			)
			.await
			.inspect_err(|err| {
				error!("Error enqueuing sign-up email: `{}`", err);
			})?;
	} else {
		debug!("An OTP was sent only just now. Not sending another one");
	}

	AppResponse::builder()
		.body(CreateAccountResponse)
		.headers(())
		.status_code(StatusCode::CREATED)
		.build()
		.into_result()
}
