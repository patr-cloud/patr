use std::collections::HashMap;

use models::api::workspace::*;
use time::OffsetDateTime;

use crate::prelude::*;

/// The handler to create a new workspace. The workspace name must be unique.
/// Gated to `FeatureNotSupported` on self-hosted — a self-hosted instance is
/// single-workspace by design; the `create-admin` command creates the singleton.
pub async fn create_workspace(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: CreateWorkspacePath,
				query: (),
				headers: CreateWorkspaceRequestHeaders {
					authorization,
					user_agent,
				},
				body: CreateWorkspaceRequestProcessed { name },
			},
		database,
		redis,
		client_ip,
		actor_data,
		state,
	}: AuthenticatedAppRequest<'_, CreateWorkspaceRequest>,
) -> Result<AppResponse<CreateWorkspaceRequest>, ErrorType> {
	cfg_if! {
		if #[cfg(feature = "cloud")] {
			use axum::http::StatusCode;

			use crate::models::permissions;

			info!("Creating workspace: `{name}`");

			let user_id = actor_data.id;
			let available = super::is_name_available(AuthenticatedAppRequest {
				request: ProcessedApiRequest {
					path: IsWorkspaceNameAvailablePath,
					query: IsWorkspaceNameAvailableQueryProcessed {
						name: name.clone(),
					},
					headers: IsWorkspaceNameAvailableRequestHeaders {
						authorization,
						user_agent,
					},
					body: IsWorkspaceNameAvailableRequestProcessed,
				},
				database,
				redis,
				client_ip,
				actor_data,
				state,
			})
			.await?
			.body
			.available;

			if !available {
				return Err(ErrorType::WorkspaceNameAlreadyExists);
			}

			query!(
				r#"
				SET CONSTRAINTS ALL DEFERRED;
				"#
			)
			.execute(&mut **database)
			.await?;

			// Create resource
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
			.fetch_one(&mut **database)
			.await
			.map_err(|e| match e {
				sqlx::Error::Database(dbe) if dbe.is_unique_violation() => {
					ErrorType::ResourceAlreadyExists
				}
				other => other.into(),
			})?
			.id;

			// Create new workspace in database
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
				&name,
				user_id,
			)
			.execute(&mut **database)
			.await
			.map_err(|err| match err {
				sqlx::Error::Database(dbe) if dbe.is_unique_violation() => {
					ErrorType::WorkspaceNameAlreadyExists
				}
				other => other.into(),
			})?;

			// Update resource's owner to workspace id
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
			.execute(&mut **database)
			.await?;

			query!(
				r#"
				SET CONSTRAINTS ALL IMMEDIATE;
				"#
			)
			.execute(&mut **database)
			.await?;

			create_default_roles_for_workspace(&mut **database, &workspace_id).await?;

			// The creator's cached permissions predate the new workspace
			permissions::mark_actor_stale(redis, &user_id).await?;

			AppResponse::builder()
				.body(CreateWorkspaceResponse {
					id: WithId::from(workspace_id),
				})
				.headers(())
				.status_code(StatusCode::CREATED)
				.build()
				.into_result()
		} else {
			let _ = (
				authorization,
				user_agent,
				name,
				database,
				redis,
				client_ip,
				actor_data,
				state,
			);
			return Err(ErrorType::FeatureNotSupported);
		}
	}
}

/// Creates the standard set of `Viewer` / `Editor` / `Admin` default roles for
/// every resource type in the workspace. These roles are seeded as ordinary
/// roles — they can be edited or deleted by workspace admins after creation.
#[instrument(skip(connection))]
async fn create_default_roles_for_workspace(
	connection: &mut DatabaseConnection,
	workspace_id: &Uuid,
) -> Result<(), ErrorType> {
	let permission_ids = query!(
		r#"
		SELECT
			id,
			name
		FROM
			permission;
		"#,
	)
	.fetch_all(&mut *connection)
	.await?
	.into_iter()
	.map(|row| (row.name, row.id))
	.collect::<HashMap<_, _>>();

	let now = OffsetDateTime::now_utc();

	for role in crate::models::permissions::default_workspace_roles() {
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
		.fetch_one(&mut *connection)
		.await
		.map_err(|err| match err {
			sqlx::Error::Database(err) if err.is_unique_violation() => ErrorType::RoleAlreadyExists,
			err => ErrorType::server_error(err),
		})?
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
		.execute(&mut *connection)
		.await?;

		trace!("Role created. Inserting permissions.");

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
		.execute(&mut *connection)
		.await?;
	}

	Ok(())
}
