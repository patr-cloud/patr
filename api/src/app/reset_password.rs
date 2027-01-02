use argon2::{Algorithm, PasswordHasher, Version, password_hash::generate_salt};
use derive_more::From;
use models::utils::validate_password;
use preprocess::Preprocessable;

use crate::{models::permissions, prelude::*};

/// The new password of a user. It follows the same rules as resetting it from
/// the dashboard.
#[::preprocess::sync]
pub struct ResetPassword {
	/// The email address of the user
	#[preprocess(trim, lowercase, email)]
	pub email: String,
	/// The new password
	#[preprocess(trim, length(min = 8), custom = "validate_password")]
	pub password: String,
}

/// Why [`reset_password`] failed
#[derive(Debug, From)]
pub enum CommandError {
	/// The email address or the password is invalid
	#[from]
	Invalid(preprocess::Error),
	/// Anything else, such as a user that doesn't exist
	#[from]
	Other(ErrorType),
}

impl From<sqlx::Error> for CommandError {
	fn from(err: sqlx::Error) -> Self {
		Self::Other(err.into())
	}
}

/// Sets a new password for a user, read from stdin, and returns the code to
/// exit with. What happened goes to stderr, and nothing goes to stdout.
pub async fn run(config: AppConfig, email: String) -> i32 {
	tracing_subscriber::fmt()
		.with_max_level(tracing::Level::ERROR)
		.with_ansi(false)
		.with_writer(std::io::stderr)
		.init();

	let mut password = String::new();
	if let Err(err) = std::io::stdin().read_line(&mut password) {
		eprintln!("Couldn't read the password from stdin: {err}");
		return 1;
	}

	let state = crate::build_state(config).await;

	crate::db::initialize(&state)
		.await
		.expect("error initializing database");

	match reset_password(&state, ResetPassword { email, password }).await {
		Ok(()) => {
			eprintln!("Reset the password");
			0
		}
		Err(CommandError::Invalid(err)) => {
			eprintln!("Invalid {}: {}", err.field, err.message);
			1
		}
		Err(CommandError::Other(err)) => {
			eprintln!("{}", Into::<String>::into(err.message()));
			1
		}
	}
}

/// Sets a new password for a user, and logs them out everywhere. For an admin
/// who is locked out of an instance that can't send them a reset email.
pub async fn reset_password(state: &AppState, reset: ResetPassword) -> Result<(), CommandError> {
	let ResetPasswordProcessed { email, password } = reset.preprocess()?;
	let hashed_password = argon2::Argon2::new_with_secret(
		state.config.password_pepper.as_ref(),
		Algorithm::Argon2id,
		Version::V0x13,
		constants::HASHING_PARAMS,
	)
	.inspect_err(|err| {
		error!("Error creating Argon2: {err}");
	})
	.map_err(ErrorType::server_error)?
	.hash_password_with_salt(password.as_bytes(), &generate_salt())
	.inspect_err(|err| {
		error!("Error hashing password: {err}");
	})
	.map_err(ErrorType::server_error)?
	.to_string();

	let mut transaction = state.database.begin().await?;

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
	.fetch_optional(&mut *transaction)
	.await?
	.ok_or(ErrorType::UserNotFound)?;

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
	.execute(&mut *transaction)
	.await?;

	query!(
		r#"
		DELETE FROM
			web_login
		WHERE
			user_id = $1;
		"#,
		user_data.id,
	)
	.execute(&mut *transaction)
	.await?;

	transaction.commit().await?;

	permissions::mark_actor_stale(&mut state.redis.clone(), &user_data.id).await?;

	Ok(())
}
