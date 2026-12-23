use crate::prelude::*;

macros::declare_api_endpoint!(
	/// The route to logout a user and end the session the request came from. Its
	/// access token and refresh token both stop working at once. The user's other
	/// sessions are left alone.
	Logout,
	POST "/auth/sign-out",
	request_headers = {
		/// The access token of the session to end
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	authentication = {
		AppAuthentication::<Self>::PlainTokenAuthenticator
	},
	client_type = [WebLogin],
	audit_log = NoAuditLogger,
);
