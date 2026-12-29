use axum::Router;

use crate::prelude::*;

/// The endpoint to accept a workspace invite
mod accept_workspace_invite;
mod api_token;
mod change_password;
mod get_user_details;
mod get_user_info;
/// The endpoint to list the pending workspace invites of the authenticated user
mod list_user_workspace_invites;
mod list_workspaces;
mod mfa;
/// The endpoints to manage the apps acting on a user's behalf
mod oauth_grants;
/// The endpoint to preview a workspace invite before accepting
mod preview_workspace_invite;
#[cfg(feature = "cloud")]
mod social_logins;
mod update_user_info;
#[expect(unused_variables)]
mod web_logins;

use self::{
	accept_workspace_invite::*,
	change_password::*,
	get_user_details::*,
	get_user_info::*,
	list_user_workspace_invites::*,
	list_workspaces::*,
	preview_workspace_invite::*,
	update_user_info::*,
};

/// Sets up the user routes
#[instrument(skip(state))]
pub async fn setup_routes(state: &AppState, host_client_types: &[ActorClientType]) -> Router {
	Router::new()
		.merge(api_token::setup_routes(state, host_client_types).await)
		.merge(mfa::setup_routes(state, host_client_types).await)
		.merge(oauth_grants::setup_routes(state, host_client_types).await)
		.merge(
			#[cfg(feature = "cloud")]
			{
				social_logins::setup_routes(state, host_client_types).await
			},
			#[cfg(not(feature = "cloud"))]
			{
				Router::new()
			},
		)
		.merge(web_logins::setup_routes(state, host_client_types).await)
		.mount_auth_endpoint(accept_workspace_invite, state, host_client_types)
		.mount_auth_endpoint(list_user_workspace_invites, state, host_client_types)
		.mount_auth_endpoint(preview_workspace_invite, state, host_client_types)
		.mount_auth_endpoint(change_password, state, host_client_types)
		.mount_auth_endpoint(get_user_details, state, host_client_types)
		.mount_auth_endpoint(get_user_info, state, host_client_types)
		.mount_auth_endpoint(list_workspaces, state, host_client_types)
		.mount_auth_endpoint(update_user_info, state, host_client_types)
}
