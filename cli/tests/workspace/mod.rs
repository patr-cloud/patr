//! Tests for the `patr workspace` commands.

pub mod create;
pub mod delete;
pub mod info;
pub mod list;
pub mod rename;
pub mod switch;

use cli::prelude::*;
use models::api::{user::*, workspace::*};
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::setup;

/// The name of the workspace the saved login isn't in.
const OTHER_NAME: &str = "other-workspace";

/// The IDs the workspace tests use.
struct Ids {
	/// The workspace the saved login is in, named [`setup::WORKSPACE_NAME`]
	current: Uuid,
	/// Another workspace of the same user, named [`OTHER_NAME`]
	other: Uuid,
	/// The owner of both
	super_admin: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			current: Uuid::parse_str("00000000000000000000000000000001").unwrap(),
			other: Uuid::parse_str("00000000000000000000000000000002").unwrap(),
			super_admin: Uuid::parse_str("00000000000000000000000000000003").unwrap(),
		}
	}

	/// The two workspaces, as the API lists them
	fn workspaces(&self) -> Vec<WithId<Workspace>> {
		[
			(self.current, setup::WORKSPACE_NAME),
			(self.other, OTHER_NAME),
		]
		.into_iter()
		.map(|(id, name)| {
			WithId::new(
				id,
				Workspace {
					name: name.to_string(),
					super_admin_id: self.super_admin,
				},
			)
		})
		.collect()
	}
}

/// Mount `GET /user/workspaces`, which is where a workspace given by name is
/// looked up, and `GET /workspace/{id}` for the one named [`OTHER_NAME`].
/// [`setup::reset`] answers for any other.
async fn mount_workspaces(server: &MockServer, ids: &Ids) {
	Mock::given(method("GET"))
		.and(path("/user/workspaces"))
		.respond_with(setup::success(ListUserWorkspacesResponse {
			workspaces: ids.workspaces(),
		}))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}", ids.other)))
		.respond_with(setup::success(GetWorkspaceInfoResponse {
			workspace: WithId::new(
				ids.other,
				Workspace {
					name: OTHER_NAME.to_string(),
					super_admin_id: ids.super_admin,
				},
			),
		}))
		.mount(server)
		.await;
}

/// The workspace each login in `state` is in, in the order they are saved:
/// Patr Cloud's and then [`setup::self_hosted`]'s, for
/// [`setup::state_on_both`].
fn current_workspaces(state: Option<AppState>) -> Vec<Option<Uuid>> {
	state
		.expect("no state was saved")
		.servers
		.iter()
		.map(|server| server.current_workspace)
		.collect()
}

/// Every request the stub API saw, as its method and its path. Unlike
/// [`setup::routes`], it has the reads of a workspace, which are what these
/// commands are about.
async fn routes(server: &MockServer) -> Vec<String> {
	setup::requests(server)
		.await
		.iter()
		.map(|request| format!("{} {}", request.method, request.url.path()))
		.collect()
}
