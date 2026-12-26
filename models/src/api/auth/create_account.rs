use crate::{prelude::*, utils::constants::USER_NAME_REGEX};

macros::declare_api_endpoint!(
	/// The route to start creating a new user account. This emails an OTP to the
	/// address, and the account is created once the user completes the sign-up
	/// with it. Signing up again replaces a sign-up that is still pending.
	CreateAccount,
	POST "/auth/sign-up",
	request_headers = {
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	request = {
		/// The email address of the user signing up. This is their unique
		/// identifier, and where their verification OTP is sent.
		#[preprocess(trim, lowercase, email)]
		pub email: String,
		/// The first name of the user
		#[preprocess(trim, regex = USER_NAME_REGEX)]
		pub first_name: String,
		/// The last name of the user
		#[preprocess(trim, regex = USER_NAME_REGEX)]
		pub last_name: String,
		/// The Cloudflare Turnstile token to verify that the request is made by a human
		#[preprocess(trim, length(min = 1))]
		pub cf_turnstile_token: String,
	},
	client_type = [WebLogin],
	audit_log = NoAuditLogger,
);
