use axum::Router;
use models::api::SignUpMode;

use crate::prelude::*;

/// The route to complete the sign up process
mod complete_sign_up;
/// The route to create a new user account
mod create_account;
/// The route to login using Docker credentials
mod docker_login;
/// The route to initiate the forgot password process
mod forgot_password;
/// The route to login a user
mod login;
/// The route to logout a user
mod logout;
/// All OAuth related routes
#[expect(unused_variables)]
mod oauth;
/// The route to renew an access token
mod renew_access_token;
/// The route to resend an OTP for verification
mod resend_otp;
/// The route to reset a user's password
mod reset_password;
/// Social-login (GitHub, …) SSO routes
#[cfg(feature = "cloud")]
mod social_login;

use self::{
	complete_sign_up::*,
	create_account::*,
	docker_login::*,
	forgot_password::*,
	login::*,
	logout::*,
	renew_access_token::*,
	resend_otp::*,
	reset_password::*,
};

/// Sets up the auth routes
#[instrument(skip(state))]
pub async fn setup_routes(state: &AppState, host_client_types: &[ActorClientType]) -> Router {
	Router::new()
		.merge(oauth::setup_routes(state, host_client_types).await)
		.merge(
			#[cfg(feature = "cloud")]
			{
				social_login::setup_routes(state, host_client_types).await
			},
			#[cfg(not(feature = "cloud"))]
			{
				Router::new()
			},
		)
		.mount_endpoint(login, state, host_client_types)
		.mount_auth_endpoint(logout, state, host_client_types)
		.mount_endpoint(create_account, state, host_client_types)
		.mount_endpoint(renew_access_token, state, host_client_types)
		.mount_endpoint(forgot_password, state, host_client_types)
		.mount_endpoint(complete_sign_up, state, host_client_types)
		.mount_endpoint(resend_otp, state, host_client_types)
		.mount_endpoint(reset_password, state, host_client_types)
		.mount_endpoint(docker_login, state, host_client_types)
}

/// Checks whether an account may be created for an email address. Every handler
/// that creates an account, or takes a step towards one, must check this first.
///
/// This is always the case in [`SignUpMode::Open`]. In
/// [`SignUpMode::InviteOnly`], the address must have a workspace invite that
/// hasn't expired. It doesn't matter which workspace the invite is for.
async fn is_sign_up_allowed(
	database: &mut DatabaseConnection,
	config: &AppConfig,
	email: &str,
) -> Result<bool, ErrorType> {
	match config.sign_up_mode {
		SignUpMode::Open => Ok(true),
		SignUpMode::InviteOnly => Ok(query!(
			r#"
			SELECT EXISTS(
				SELECT
					1
				FROM
					workspace_user_invite
				WHERE
					email = $1::CITEXT AND
					expiry > NOW()
			) AS "is_invited!: bool";
			"#,
			email,
		)
		.fetch_one(&mut *database)
		.await?
		.is_invited),
	}
}
