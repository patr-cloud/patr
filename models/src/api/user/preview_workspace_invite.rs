use crate::prelude::*;

macros::declare_api_endpoint!(
	/// Route to preview a workspace invite before accepting it. Returns the name
	/// of the workspace the invite is for, so the accept page can ask the user
	/// to confirm ("You've been invited to join {workspace}"). The caller must
	/// own the email address the invite was sent to. Does not consume the
	/// invite.
	PreviewWorkspaceInvite,
	POST "/user/workspace-invite/preview",
	request_headers = {
		/// The authorization token
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	authentication = {
		AppAuthentication::<Self>::PlainTokenAuthenticator
	},
	request = {
		/// The ID of the invite to preview
		#[preprocess(none)]
		pub invite_id: Uuid,
	},
	response = {
		/// The name of the workspace the invite is for
		pub workspace_name: String,
	},
	client_type = [WebLogin],
	audit_log = NoAuditLogger,
);
