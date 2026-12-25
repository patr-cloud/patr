use crate::{
	prelude::*,
	utils::{constants::OTP_VERIFICATION_TOKEN_REGEX, validate_password},
};

macros::declare_api_endpoint!(
	/// Route when user verifies his identity/recovery-method by entering the OTP
	/// sent to their recovery method which is email/phone-number.
	/// This route will complete the sign-up process of the user.
	CompleteSignUp,
	POST "/auth/join",
	request_headers = {
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	request = {
		/// The email address of the user verifying their account
		#[preprocess(trim, lowercase, email)]
		pub email: String,
		/// The OTP which will validate the verification
		#[preprocess(trim, length(min = 6, max = 7), regex = OTP_VERIFICATION_TOKEN_REGEX)]
		pub verification_token: String,
		/// The password for the new account. It is only asked for along with the
		/// OTP, so that it always comes from whoever owns the email address.
		///
		/// The password policy:
		/// Minimum length (often at least 8 characters).
		/// At least one uppercase letter.
		/// At least one lowercase letter.
		/// At least one digit.
		/// At least one special character (e.g., !@#$%^&*)
		#[preprocess(trim, length(min = 8), custom = "validate_password")]
		pub password: String,
		/// The Cloudflare Turnstile token to verify that the request is made by a human
		#[preprocess(trim, length(min = 1))]
		pub cf_turnstile_token: String,
	},
	response = {
		/// Upon login, the route responds with an access token and a refresh token.
		/// The access token is used to authenticate the user, implying that the user is logged in
		/// once the route is completed successfully.
		pub access_token: String,
		/// The access token has a expiry, and the refresh token (below) is used to
		/// renew the access token.
		/// It contains the login_id and the refresh_token concatinated together.
		pub refresh_token: String,
	},
	client_type = [WebLogin],
	audit_log = NoAuditLogger,
);
