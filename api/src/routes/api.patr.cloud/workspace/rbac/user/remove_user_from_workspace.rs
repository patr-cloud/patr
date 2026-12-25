use axum::http::StatusCode;
use models::api::workspace::rbac::user::*;

use crate::{models::permissions, prelude::*};

/// The handler to remove a user from a workspace. This will remove the user
/// from the workspace, and mark their cached permissions stale. If the
/// `cancel_invites` query parameter is set to true, the pending invites they
/// sent for this workspace are deleted too.
pub async fn remove_user_from_workspace(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: RemoveUserFromWorkspacePath {
					workspace_id,
					user_id,
				},
				query: RemoveUserFromWorkspaceQueryProcessed { cancel_invites },
				headers:
					RemoveUserFromWorkspaceRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: RemoveUserFromWorkspaceRequestProcessed,
			},
		database,
		redis,
		client_ip: _,
		actor_data: _,
		state: _,
	}: AuthenticatedAppRequest<'_, RemoveUserFromWorkspaceRequest>,
) -> Result<AppResponse<RemoveUserFromWorkspaceRequest>, ErrorType> {
	info!("Removing user `{user_id}` from workspace `{workspace_id}`");

	if cancel_invites {
		// Lock the invites before deleting their roles, so that any that are being
		// accepted finish first.
		let invite_ids = query!(
			r#"
			SELECT
				id
			FROM
				workspace_user_invite
			WHERE
				workspace_id = $1 AND
				invited_by = $2
			ORDER BY
				id
			FOR UPDATE;
			"#,
			workspace_id,
			user_id,
		)
		.fetch_all(&mut **database)
		.await?
		.into_iter()
		.map(|row| row.id)
		.collect::<Vec<_>>();

		query!(
			r#"
			DELETE FROM
				workspace_user_invite_role
			WHERE
				invite_id = ANY($1::UUID[]);
			"#,
			&invite_ids as _,
		)
		.execute(&mut **database)
		.await?;

		query!(
			r#"
			DELETE FROM
				workspace_user_invite
			WHERE
				id = ANY($1::UUID[]);
			"#,
			&invite_ids as _,
		)
		.execute(&mut **database)
		.await?;

		info!("Cancelled {} invite(s) sent by the user", invite_ids.len());
	}

	query!(
		r#"
		DELETE FROM
			role_binding
		WHERE
			actor_id IN (
				SELECT
					actor_id
				FROM
					workspace_user
				WHERE
					user_id = $1 AND
					workspace_id = $2
			);
		"#,
		user_id,
		workspace_id,
	)
	.execute(&mut **database)
	.await?;

	let actor_id = query!(
		r#"
		DELETE FROM
			workspace_user
		WHERE
			workspace_id = $1 AND
			user_id = $2
		RETURNING
			actor_id;
		"#,
		workspace_id,
		user_id
	)
	.fetch_optional(&mut **database)
	.await?
	.ok_or(ErrorType::UserNotFound)?
	.actor_id;

	query!(
		r#"
		DELETE FROM
			workspace_actor
		WHERE
			id = $1;
		"#,
		&actor_id,
	)
	.execute(&mut **database)
	.await?;

	info!("User removed. Marking cached permissions stale");

	permissions::mark_actor_stale(redis, &user_id).await?;

	AppResponse::builder()
		.body(RemoveUserFromWorkspaceResponse)
		.headers(())
		.status_code(StatusCode::ACCEPTED)
		.build()
		.into_result()
}
