use std::ops::Add;

use axum::http::StatusCode;
use models::api::workspace::rbac::user::*;
use time::OffsetDateTime;

use crate::prelude::*;

/// The handler to resend a pending workspace invite. Requires the permission to
/// modify roles. Refreshes the expiry, and sends the invite email again. The
/// accept link and the invited roles are left unchanged.
pub async fn resend_workspace_invite(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: ResendWorkspaceInvitePath {
					workspace_id,
					invite_id,
				},
				query: (),
				headers:
					ResendWorkspaceInviteRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: ResendWorkspaceInviteRequestProcessed,
			},
		database,
		redis: _,
		client_ip: _,
		actor_data,
		mut state,
	}: AuthenticatedAppRequest<'_, ResendWorkspaceInviteRequest>,
) -> Result<AppResponse<ResendWorkspaceInviteRequest>, ErrorType> {
	info!("Resending invite `{invite_id}` in workspace `{workspace_id}`");

	let now = OffsetDateTime::now_utc();

	let expiry = now.add(constants::WORKSPACE_INVITE_VALIDITY);

	// The invite must exist and belong to this workspace.
	let Some(invite) = query!(
		r#"
		UPDATE
			workspace_user_invite
		SET
			expiry = $1,
			invited_by = $2,
			created = $3
		WHERE
			id = $4 AND
			workspace_id = $5
		RETURNING
			email;
		"#,
		expiry,
		actor_data.id,
		now,
		invite_id,
		workspace_id,
	)
	.fetch_optional(&mut **database)
	.await?
	else {
		return Err(ErrorType::InviteNotFound);
	};

	let workspace_name = query!(
		r#"
		SELECT
			name::TEXT AS "name!"
		FROM
			workspace
		WHERE
			id = $1;
		"#,
		workspace_id,
	)
	.fetch_one(&mut **database)
	.await?
	.name;

	info!("Invite `{invite_id}` refreshed. Resending invite email");

	// Cloud serves the dashboard on `app.`; self-hosted off the base domain.
	let base_domain = &state.config.server.base_domain;
	let dashboard_url = if cfg!(feature = "cloud") {
		format!("https://app.{base_domain}")
	} else {
		format!("https://{base_domain}")
	};
	let accept_url = reqwest::Url::parse_with_params(
		&format!("{dashboard_url}/accept-invite"),
		[
			("inviteId", invite_id.to_string().as_str()),
			("email", &invite.email),
		],
	)?
	.to_string();

	state
		.worker
		.send_email(
			invite.email.clone(),
			WorkspaceInviteEmail {
				workspace_name,
				invited_by: actor_data.actor.display_name(),
				email: invite.email,
				accept_url: accept_url.clone(),
				expiry: constants::WORKSPACE_INVITE_VALIDITY,
			},
		)
		.await
		.inspect_err(|err| {
			error!("Error enqueuing invite email: `{err}`");
		})?;

	AppResponse::builder()
		.body(ResendWorkspaceInviteResponse { accept_url })
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
