use axum::http::StatusCode;
use models::api::{WithId, user::*};

use crate::prelude::*;

/// The handler to list the workspace invites that the authenticated user can
/// still accept. These are the invites sent to the email address of their
/// account.
pub async fn list_user_workspace_invites(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: ListUserWorkspaceInvitesPath,
				query: (),
				headers:
					ListUserWorkspaceInvitesRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: ListUserWorkspaceInvitesRequestProcessed,
			},
		database,
		redis: _,
		client_ip: _,
		actor_data,
		state: _,
	}: AuthenticatedAppRequest<'_, ListUserWorkspaceInvitesRequest>,
) -> Result<AppResponse<ListUserWorkspaceInvitesRequest>, ErrorType> {
	info!("Listing pending invites for user `{}`", actor_data.id);

	// `invited_by` can name any kind of actor, whether or not they're still in
	// the workspace.
	let invites = query!(
		r#"
		SELECT
			workspace_user_invite.id,
			workspace_user_invite.expiry,
			workspace.name::TEXT AS "workspace_name!",
			COALESCE(
				inviter.first_name || ' ' || inviter.last_name,
				service_account.name,
				runner.name
			) AS "inviter_name!"
		FROM
			"user"
		INNER JOIN
			workspace_user_invite
		ON
			workspace_user_invite.email = "user".email
		INNER JOIN
			workspace
		ON
			workspace.id = workspace_user_invite.workspace_id
		LEFT JOIN
			"user" AS inviter
		ON
			inviter.id = workspace_user_invite.invited_by
		LEFT JOIN
			service_account
		ON
			service_account.id = workspace_user_invite.invited_by
		LEFT JOIN
			runner
		ON
			runner.id = workspace_user_invite.invited_by
		WHERE
			"user".id = $1 AND
			workspace_user_invite.expiry > NOW() AND
			workspace.deleted IS NULL
		ORDER BY
			workspace_user_invite.created DESC,
			workspace_user_invite.id;
		"#,
		actor_data.id,
	)
	.fetch_all(&mut **database)
	.await?
	.into_iter()
	.map(|row| {
		WithId::new(
			row.id,
			UserWorkspaceInvite {
				workspace_name: row.workspace_name,
				inviter_name: row.inviter_name,
				expiry: row.expiry,
			},
		)
	})
	.collect();

	AppResponse::builder()
		.body(ListUserWorkspaceInvitesResponse { invites })
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
