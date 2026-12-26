use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use ts_rs::TS;

use crate::prelude::*;

/// A pending invite to join a workspace, as shown to the user it was sent to.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UserWorkspaceInvite {
	/// The name of the workspace the invite is for
	pub workspace_name: String,
	/// The name of the user who sent the invite
	pub inviter_name: String,
	/// When the invite expires
	#[ts(type = "Date")]
	pub expiry: OffsetDateTime,
}

macros::declare_api_endpoint!(
	/// Route to list the workspace invites sent to the currently authenticated
	/// user's email address that they can still accept.
	ListUserWorkspaceInvites,
	GET "/user/workspace-invite",
	request_headers = {
		/// The authorization token
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	authentication = {
		AppAuthentication::<Self>::PlainTokenAuthenticator
	},
	response = {
		/// The list of pending invites, each with its invite ID
		pub invites: Vec<WithId<UserWorkspaceInvite>>,
	},
	client_type = [WebLogin],
	audit_log = NoAuditLogger,
);
