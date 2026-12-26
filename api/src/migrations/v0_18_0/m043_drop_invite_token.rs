//! Drops the token from workspace invites. An invite is now checked against the
//! email address of whoever opens it, so the link doesn't carry a secret.
//!
//! - `token_expiry` becomes `expiry`, along with its index. The NOT NULL constraint keeps the name
//!   it was created with, so it's renamed with the column.
//! - `(email, expiry)` is indexed, for finding the pending invites of an email address across all
//!   workspaces.
//! - Existing invites are kept, and the links already sent for them still work.

use crate::prelude::*;

#[macros::migration]
async fn migrate(
	connection: &mut DatabaseConnection,
	_config: &AppConfig,
) -> Result<(), ErrorType> {
	sqlx::query(
		r#"
		ALTER TABLE workspace_user_invite
		DROP COLUMN token_hash;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER TABLE workspace_user_invite
		RENAME COLUMN token_expiry TO expiry;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER TABLE workspace_user_invite
		RENAME CONSTRAINT workspace_user_invite_token_expiry_not_null
		TO workspace_user_invite_expiry_not_null;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		ALTER INDEX workspace_user_invite_idx_token_expiry
		RENAME TO workspace_user_invite_idx_expiry;
		"#,
	)
	.execute(&mut *connection)
	.await?;

	sqlx::query(
		r#"
		CREATE INDEX
			workspace_user_invite_idx_email_expiry
		ON
			workspace_user_invite(email, expiry);
		"#,
	)
	.execute(&mut *connection)
	.await?;

	Ok(())
}
