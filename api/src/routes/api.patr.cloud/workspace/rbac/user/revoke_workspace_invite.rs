use axum::http::StatusCode;
use models::api::workspace::rbac::user::*;

use crate::prelude::*;

/// The handler to revoke a pending workspace invite. Requires the permission to
/// modify roles. Once revoked, the invite link no longer works.
pub async fn revoke_workspace_invite(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: RevokeWorkspaceInvitePath {
					workspace_id,
					invite_id,
				},
				query: (),
				headers:
					RevokeWorkspaceInviteRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: RevokeWorkspaceInviteRequestProcessed,
			},
		database,
		redis: _,
		client_ip: _,
		actor_data: _,
		state: _,
	}: AuthenticatedAppRequest<'_, RevokeWorkspaceInviteRequest>,
) -> Result<AppResponse<RevokeWorkspaceInviteRequest>, ErrorType> {
	info!("Revoking invite `{invite_id}` from workspace `{workspace_id}`");

	// Scope the lookup to the workspace so an admin of one workspace cannot
	// touch invites belonging to another. Locked so that an accept in flight
	// finishes first, and there is nothing left to revoke if it went through.
	query!(
		r#"
		SELECT
			id
		FROM
			workspace_user_invite
		WHERE
			id = $1 AND
			workspace_id = $2
		FOR UPDATE;
		"#,
		invite_id,
		workspace_id,
	)
	.fetch_optional(&mut **database)
	.await?
	.ok_or(ErrorType::InviteNotFound)?;

	// Delete the role rows first (no cascade), then the invite itself.
	query!(
		r#"
		DELETE FROM
			workspace_user_invite_role
		WHERE
			invite_id = $1;
		"#,
		invite_id,
	)
	.execute(&mut **database)
	.await?;

	query!(
		r#"
		DELETE FROM
			workspace_user_invite
		WHERE
			id = $1 AND
			workspace_id = $2;
		"#,
		invite_id,
		workspace_id,
	)
	.execute(&mut **database)
	.await?;

	AppResponse::builder()
		.body(RevokeWorkspaceInviteResponse)
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
