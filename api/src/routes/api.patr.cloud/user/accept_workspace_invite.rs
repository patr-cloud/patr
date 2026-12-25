use axum::http::StatusCode;
use models::api::user::*;
use time::OffsetDateTime;

use crate::{models::permissions, prelude::*};

/// The handler for the authenticated user to accept a workspace invite. The
/// caller must own the email address the invite was sent to, otherwise the
/// invite is rejected.
pub async fn accept_workspace_invite(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: AcceptWorkspaceInvitePath,
				query: (),
				headers:
					AcceptWorkspaceInviteRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: AcceptWorkspaceInviteRequestProcessed { invite_id },
			},
		database,
		redis,
		client_ip: _,
		actor_data,
		mut state,
	}: AuthenticatedAppRequest<'_, AcceptWorkspaceInviteRequest>,
) -> Result<AppResponse<AcceptWorkspaceInviteRequest>, ErrorType> {
	info!("User `{}` accepting invite `{invite_id}`", actor_data.id);

	let now = OffsetDateTime::now_utc();

	// Lock the invite so that a revoke, or another accept, either finishes first
	// and leaves nothing to accept, or waits for this one.
	let Some(invite) = query!(
		r#"
		SELECT
			workspace_user_invite.workspace_id,
			workspace_user_invite.email,
			workspace_user_invite.expiry,
			workspace_user_invite.invited_by,
			workspace.name::TEXT AS "workspace_name!"
		FROM
			workspace_user_invite
		INNER JOIN
			workspace
		ON
			workspace.id = workspace_user_invite.workspace_id
		WHERE
			workspace_user_invite.id = $1 AND
			workspace.deleted IS NULL
		FOR UPDATE OF
			workspace_user_invite;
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

	let workspace_id = invite.workspace_id;

	let actor_id = query!(
		r#"
		INSERT INTO
			workspace_actor(id, workspace_id, actor_type)
		VALUES
			(gen_random_uuid(), $1, 'user')
		RETURNING id;
		"#,
		workspace_id,
	)
	.fetch_one(&mut **database)
	.await?
	.id;

	query!(
		r#"
		INSERT INTO
			workspace_user(user_id, workspace_id, actor_id)
		VALUES
			($1, $2, $3);
		"#,
		actor_data.id,
		workspace_id,
		&actor_id,
	)
	.execute(&mut **database)
	.await
	.map_err(|err| match err {
		sqlx::Error::Database(db_err) if db_err.is_unique_violation() => {
			ErrorType::UserAlreadyMember
		}
		other => ErrorType::server_error(other),
	})?;

	// The invite rows already carry concrete scopes; mint bindings directly,
	// attributing the grant to the inviter.
	query!(
		r#"
		INSERT INTO
			role_binding(
				id,
				workspace_id,
				actor_id,
				role_id,
				scope_id,
				created,
				created_by
			)
		SELECT
			gen_random_uuid(),
			ir.workspace_id,
			$1,
			ir.role_id,
			ir.scope_id,
			NOW(),
			$3
		FROM
			workspace_user_invite_role ir
		WHERE
			ir.invite_id = $2
		ON CONFLICT
			(actor_id, role_id, scope_id)
		DO NOTHING;
		"#,
		actor_id,
		invite_id,
		invite.invited_by,
	)
	.execute(&mut **database)
	.await?;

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
			id = $1;
		"#,
		invite_id,
	)
	.execute(&mut **database)
	.await?;

	info!("Invite accepted. Letting the inviter know");

	// `invited_by` can name someone who has left since, and who shouldn't hear
	// about the workspace any more.
	let inviter = query!(
		r#"
		SELECT
			"user".email,
			"user".first_name
		FROM
			"user"
		WHERE
			"user".id = $1 AND
			(
				EXISTS(
					SELECT
						1
					FROM
						workspace_user
					WHERE
						workspace_user.user_id = "user".id AND
						workspace_user.workspace_id = $2
				) OR EXISTS(
					SELECT
						1
					FROM
						workspace
					WHERE
						workspace.super_admin_id = "user".id AND
						workspace.id = $2
				)
			);
		"#,
		invite.invited_by,
		workspace_id,
	)
	.fetch_optional(&mut **database)
	.await?;

	if let Some(inviter) = inviter {
		// Not being able to tell the inviter is no reason to fail the join
		if let Err(err) = state
			.worker
			.send_email(
				inviter.email,
				WorkspaceInviteAcceptedEmail {
					first_name: inviter.first_name,
					member_name: actor_data.actor.display_name(),
					email: invite.email,
					workspace_name: invite.workspace_name,
				},
			)
			.await
		{
			error!("Error enqueuing invite accepted email: `{err}`");
		}
	}

	info!("Marking cached permissions stale");

	permissions::mark_actor_stale(redis, &actor_data.id).await?;

	AppResponse::builder()
		.body(AcceptWorkspaceInviteResponse {
			id: WithId::from(workspace_id),
		})
		.headers(())
		.status_code(StatusCode::ACCEPTED)
		.build()
		.into_result()
}
