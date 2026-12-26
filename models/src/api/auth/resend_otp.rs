use crate::prelude::*;

macros::declare_api_endpoint!(
	/// Route to resend the sign-up OTP to an email address. The response is the
	/// same whether or not an OTP was sent.
	ResendOtp,
	POST "/auth/resend-otp",
	request_headers = {
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	request = {
		/// The email address of the user
		#[preprocess(trim, lowercase, email)]
		pub email: String,
	},
	client_type = [WebLogin],
	audit_log = NoAuditLogger,
);
