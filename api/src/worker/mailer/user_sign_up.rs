use macros::EmailTemplate;
use serde::{Deserialize, Serialize};

use crate::utils::assets::email_images as filters;

/// The email template for the user sign up email. This email is sent to the
/// user when they sign up, and contains an OTP for verification.
#[derive(Debug, Clone, Serialize, Deserialize, EmailTemplate)]
#[template(path = "user-sign-up", subject = "Your Patr sign-up code")]
#[serde(rename_all = "camelCase")]
pub struct UserSignUpEmail {
	/// The first name of the user who signed up.
	pub first_name: String,
	/// The email address the user signed up with. Used to pre-fill the
	/// confirmation form via the deep link.
	pub email: String,
	/// The OTP to be sent to the user for verification.
	pub otp: String,
	/// How long the OTP is valid for.
	pub otp_expiry: time::Duration,
}
