//! Tests for the `patr role` commands.

pub mod create;
pub mod delete;
pub mod info;
pub mod list;
pub mod update;

use std::collections::BTreeSet;

use cli::prelude::*;
use models::api::workspace::rbac::{ListAllPermissionsResponse, Permission, role::*};
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::setup;

/// The role the tests work on.
pub const ROLE_NAME: &str = "Editor";
/// What [`ROLE_NAME`] is for.
const DESCRIPTION: &str = "Edits deployments";
/// The two permissions the workspace has.
const VIEW: &str = "deployment.view";
const EDIT: &str = "deployment.edit";

/// The IDs the role tests use.
struct Ids {
	workspace: Uuid,
	role: Uuid,
	/// The permission named [`VIEW`]
	view: Uuid,
	/// The permission named [`EDIT`]
	edit: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: setup::uuid(1),
			role: setup::uuid(2),
			view: setup::uuid(3),
			edit: setup::uuid(4),
		}
	}

	/// The path of the workspace's roles in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/rbac/role", self.workspace)
	}

	/// The path of the role in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.role)
	}
}

/// A role with the given name, built-in or not.
pub fn role(name: &str, built_in: bool) -> Role {
	Role {
		name: name.to_string(),
		description: DESCRIPTION.to_string(),
		is_immutable: built_in,
	}
}

/// Mount `GET /workspace/{id}/rbac/role`, which is where a role given by
/// name is looked up, and where the names of the roles in a binding come
/// from.
pub async fn mount_roles(server: &MockServer, workspace_id: Uuid, roles: Vec<WithId<Role>>) {
	let total = roles.len();

	Mock::given(method("GET"))
		.and(path(format!("/workspace/{workspace_id}/rbac/role")))
		.respond_with(setup::success_list(ListAllRolesResponse { roles }, total))
		.mount(server)
		.await;
}

/// Mount [`ROLE_NAME`], built-in or not, granting `permissions`: the list it
/// is looked up in by name, and the role itself.
async fn mount_role(server: &MockServer, ids: &Ids, built_in: bool, permissions: &[Uuid]) {
	let role = WithId::new(ids.role, role(ROLE_NAME, built_in));

	mount_roles(server, ids.workspace, vec![role.clone()]).await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(setup::success(GetRoleInfoResponse {
			role,
			permissions: permissions.iter().copied().collect::<BTreeSet<_>>(),
		}))
		.mount(server)
		.await;
}

/// Mount `GET /workspace/{id}/rbac/permission`, which is where a permission
/// given by name is looked up.
async fn mount_permissions(server: &MockServer, ids: &Ids) {
	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/rbac/permission",
			ids.workspace
		)))
		.respond_with(setup::success(ListAllPermissionsResponse {
			permissions: [
				(ids.view, VIEW, "See deployments"),
				(ids.edit, EDIT, "Change deployments"),
			]
			.into_iter()
			.map(|(id, name, description)| {
				WithId::new(
					id,
					Permission {
						name: name.to_string(),
						description: description.to_string(),
					},
				)
			})
			.collect(),
		}))
		.mount(server)
		.await;
}

/// Mount `PATCH /workspace/{id}/rbac/role/{role_id}`.
async fn mount_update(server: &MockServer, ids: &Ids) {
	Mock::given(method("PATCH"))
		.and(path(ids.route()))
		.respond_with(setup::success(UpdateRoleResponse))
		.mount(server)
		.await;
}
