use macros::EmailTemplate;
use serde::{Deserialize, Serialize};

use crate::utils::assets::email_images as filters;

/// The email template for the workspace invite accepted email. This email is
/// sent to whoever sent an invite, when the person they invited joins the
/// workspace, so that they can remove anyone they didn't mean to invite.
#[derive(Debug, Clone, Serialize, Deserialize, EmailTemplate)]
#[template(
	path = "workspace-invite-accepted",
	subject = "{{ member_name|user_text }} joined {{ workspace_name|user_text }}"
)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceInviteAcceptedEmail {
	/// The first name of the user who sent the invite.
	pub first_name: String,
	/// The name of the user who joined the workspace.
	pub member_name: String,
	/// The email address that was invited.
	pub email: String,
	/// The name of the workspace that the user joined.
	pub workspace_name: String,
}
