use axum::http::StatusCode;
use models::api::user::*;
use time::OffsetDateTime;

use crate::prelude::*;

/// The handler to preview a workspace invite before accepting. The caller must
/// own the email address the invite was sent to. Returns the workspace name for
/// the confirmation screen, and does not consume the invite.
pub async fn preview_workspace_invite(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: PreviewWorkspaceInvitePath,
				query: (),
				headers:
					PreviewWorkspaceInviteRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: PreviewWorkspaceInviteRequestProcessed { invite_id },
			},
		database,
		redis: _,
		client_ip: _,
		actor_data,
		state: _,
	}: AuthenticatedAppRequest<'_, PreviewWorkspaceInviteRequest>,
) -> Result<AppResponse<PreviewWorkspaceInviteRequest>, ErrorType> {
	info!("Previewing invite `{invite_id}`");

	let now = OffsetDateTime::now_utc();

	let Some(invite) = query!(
		r#"
		SELECT
			workspace_user_invite.email,
			workspace_user_invite.expiry,
			workspace.name::TEXT AS "workspace_name!"
		FROM
			workspace_user_invite
		INNER JOIN
			workspace
		ON
			workspace.id = workspace_user_invite.workspace_id
		WHERE
			workspace_user_invite.id = $1 AND
			workspace.deleted IS NULL;
		"#,
		invite_id,
	)
	.fetch_optional(&mut **database)
	.await?
	else {
		return Err(ErrorType::InviteNotFound);
	};

	let owns_email = query!(
		r#"
		SELECT EXISTS(
			SELECT
				1
			FROM
				"user"
			WHERE
				id = $1 AND
				email = $2::CITEXT
		) AS "owns_email!: bool";
		"#,
		actor_data.id,
		invite.email,
	)
	.fetch_one(&mut **database)
	.await?
	.owns_email;

	if !owns_email {
		return Err(ErrorType::InviteEmailMismatch);
	}

	// Only past the ownership check, so that nobody else can tell whether an
	// invite has expired.
	if invite.expiry <= now {
		return Err(ErrorType::InviteExpired);
	}

	AppResponse::builder()
		.body(PreviewWorkspaceInviteResponse {
			workspace_name: invite.workspace_name,
		})
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
