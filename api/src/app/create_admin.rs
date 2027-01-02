use std::collections::HashMap;

use argon2::{Algorithm, PasswordHasher, Version, password_hash::generate_salt};
use derive_more::From;
use models::utils::{
	constants::{RESOURCE_NAME_REGEX, USER_NAME_REGEX},
	validate_password,
};
use preprocess::Preprocessable;
use time::OffsetDateTime;

use crate::{models::permissions, prelude::*};

/// The details of a self-hosted instance's admin and its workspace. They follow
/// the same rules as signing up and creating a workspace.
#[::preprocess::sync]
pub struct CreateAdmin {
	/// The email address that the admin logs in with
	#[preprocess(trim, lowercase, email)]
	pub email: String,
	/// The first name of the admin
	#[preprocess(trim, regex = USER_NAME_REGEX)]
	pub first_name: String,
	/// The last name of the admin
	#[preprocess(trim, regex = USER_NAME_REGEX)]
	pub last_name: String,
	/// The password that the admin logs in with
	#[preprocess(trim, length(min = 8), custom = "validate_password")]
	pub password: String,
	/// The name of the workspace
	#[preprocess(trim, regex = RESOURCE_NAME_REGEX)]
	pub workspace_name: String,
}

/// Why [`create_admin`] failed
#[derive(Debug, From)]
pub enum CommandError {
	/// One of the details is invalid
	#[from]
	Invalid(preprocess::Error),
	/// The instance already has a workspace
	WorkspaceExists,
	/// Anything else, such as an email address that is taken
	#[from]
	Other(ErrorType),
}

impl From<sqlx::Error> for CommandError {
	fn from(err: sqlx::Error) -> Self {
		Self::Other(err.into())
	}
}

/// Creates the admin of a self-hosted instance and the workspace they own, with
/// the password read from stdin, and returns the code to exit with: 3 if there
/// is a workspace already. What happened goes to stderr, and nothing goes to
/// stdout.
pub async fn run(
	config: AppConfig,
	email: String,
	first_name: String,
	last_name: String,
	workspace_name: String,
) -> i32 {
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

	let admin = CreateAdmin {
		email,
		first_name,
		last_name,
		password,
		workspace_name,
	};
	match create_admin(&state, admin).await {
		Ok(()) => {
			eprintln!("Created the admin and the workspace");
			0
		}
		Err(CommandError::WorkspaceExists) => {
			eprintln!("A workspace already exists");
			3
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

/// Creates the admin of a self-hosted instance, and the workspace they own.
/// Fails if the instance already has a workspace.
pub async fn create_admin(state: &AppState, admin: CreateAdmin) -> Result<(), CommandError> {
	let CreateAdminProcessed {
		email,
		first_name,
		last_name,
		password,
		workspace_name,
	} = admin.preprocess()?;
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

	// Held until the transaction ends, so that two runs can't both find that
	// there's no workspace.
	query!(
		r#"
		LOCK TABLE workspace IN SHARE ROW EXCLUSIVE MODE;
		"#
	)
	.execute(&mut *transaction)
	.await?;

	let workspace = query!(
		r#"
		SELECT
			id
		FROM
			workspace
		LIMIT 1;
		"#
	)
	.fetch_optional(&mut *transaction)
	.await?;

	if workspace.is_some() {
		return Err(CommandError::WorkspaceExists);
	}

	let now = OffsetDateTime::now_utc();
	let user_id = Uuid::new_v4();

	query!(
		r#"
		INSERT INTO
			actor(id, actor_type, created)
		VALUES
			($1, 'user', $2);
		"#,
		user_id,
		now,
	)
	.execute(&mut *transaction)
	.await?;

	query!(
		r#"
		INSERT INTO
			"user"(
				id,
				password,
				first_name,
				last_name,
				created,
				email,
				workspace_limit,
				password_reset_token,
				password_reset_token_expiry,
				password_reset_attempts,
				mfa_secret
			)
		VALUES
			(
				$1,
				$2,
				$3,
				$4,
				$5,
				$6,
				$7,
				NULL,
				NULL,
				NULL,
				NULL
			);
		"#,
		user_id,
		hashed_password,
		&*first_name,
		&*last_name,
		now,
		&*email,
		constants::DEFAULT_WORKSPACE_LIMIT,
	)
	.execute(&mut *transaction)
	.await
	.map_err(|err| match err {
		sqlx::Error::Database(err) if err.is_unique_violation() => ErrorType::EmailUnavailable,
		err => err.into(),
	})?;

	query!(
		r#"
		SET CONSTRAINTS ALL DEFERRED;
		"#
	)
	.execute(&mut *transaction)
	.await?;

	let workspace_id = query!(
		r#"
		INSERT INTO
			resource(
				id,
				resource_type_id,
				workspace_id,
				created
			)
		VALUES
			(
				GENERATE_RESOURCE_ID(),
				(SELECT id FROM resource_type WHERE name = 'workspace'),
				gen_random_uuid(),
				NOW()
			)
		RETURNING id;
		"#,
	)
	.fetch_one(&mut *transaction)
	.await?
	.id;

	query!(
		r#"
		INSERT INTO
			workspace(
				id,
				name,
				super_admin_id,
				deleted
			)
		VALUES
			($1, $2, $3, NULL);
		"#,
		workspace_id,
		&*workspace_name,
		user_id,
	)
	.execute(&mut *transaction)
	.await?;

	query!(
		r#"
		UPDATE
			resource
		SET
			workspace_id = $1
		WHERE
			id = $2;
		"#,
		workspace_id,
		workspace_id,
	)
	.execute(&mut *transaction)
	.await?;

	query!(
		r#"
		SET CONSTRAINTS ALL IMMEDIATE;
		"#
	)
	.execute(&mut *transaction)
	.await?;

	let permission_ids = query!(
		r#"
		SELECT
			id,
			name
		FROM
			permission;
		"#,
	)
	.fetch_all(&mut *transaction)
	.await?
	.into_iter()
	.map(|row| (row.name, row.id))
	.collect::<HashMap<_, _>>();

	for role in permissions::default_workspace_roles() {
		let role_id = query!(
			r#"
			INSERT INTO
				resource(
					id,
					resource_type_id,
					workspace_id,
					created,
					deleted
				)
			VALUES
				(
					GENERATE_RESOURCE_ID(),
					(SELECT id FROM resource_type WHERE name = 'role'),
					$1,
					$2,
					NULL
				)
			RETURNING id;
			"#,
			workspace_id,
			now,
		)
		.fetch_one(&mut *transaction)
		.await?
		.id;

		query!(
			r#"
			INSERT INTO
				role(
					id,
					workspace_id,
					name,
					description,
					is_immutable
				)
			VALUES
				(
					$1,
					$2,
					$3,
					$4,
					TRUE
				);
			"#,
			role_id,
			workspace_id,
			role.name,
			role.description,
		)
		.execute(&mut *transaction)
		.await?;

		let role_permission_ids = role
			.permissions
			.iter()
			.map(|permission| {
				permission_ids
					.get(&permission.to_string())
					.copied()
					.ok_or_else(|| {
						ErrorType::server_error(format!(
							"permission `{permission}` missing from permission table"
						))
					})
			})
			.collect::<Result<Vec<_>, _>>()?;

		query!(
			r#"
			INSERT INTO
				role_permission(role_id, permission_id)
			SELECT
				$1,
				UNNEST($2::UUID[]);
			"#,
			role_id,
			&role_permission_ids as _,
		)
		.execute(&mut *transaction)
		.await?;
	}

	transaction.commit().await?;

	Ok(())
}
