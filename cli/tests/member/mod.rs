//! Tests for the `patr member` commands.

pub mod grant;
pub mod info;
pub mod list;
pub mod remove;
pub mod revoke;

use cli::prelude::*;
use models::api::workspace::{ResourceInfo, rbac::user::*};
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::{
	apply::{external_deployment, mount_deployment_list},
	role::{ROLE_NAME, mount_roles, role},
	setup,
};

/// The email of the member the tests work on.
const EMAIL: &str = "grace@example.com";
/// A role that member holds on the whole workspace.
const VIEWER: &str = "Viewer";
/// The deployment [`ROLE_NAME`] is granted on.
const DEPLOYMENT_NAME: &str = "web";

/// The IDs the member tests use.
struct Ids {
	workspace: Uuid,
	owner: Uuid,
	member: Uuid,
	/// The role named [`ROLE_NAME`]
	editor: Uuid,
	/// The role named [`VIEWER`]
	viewer: Uuid,
	deployment: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: setup::uuid(1),
			owner: setup::uuid(2),
			member: setup::uuid(3),
			editor: setup::uuid(4),
			viewer: setup::uuid(5),
			deployment: setup::uuid(6),
		}
	}

	/// The path of the workspace's members in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/rbac/user", self.workspace)
	}

	/// The path of the member in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.member)
	}

	/// [`VIEWER`] on the whole workspace
	fn viewer_on_workspace(&self) -> RoleBindingGrant {
		RoleBindingGrant {
			role_id: self.viewer,
			resource_id: self.workspace,
		}
	}

	/// [`ROLE_NAME`] on [`DEPLOYMENT_NAME`]
	fn editor_on_deployment(&self) -> RoleBindingGrant {
		RoleBindingGrant {
			role_id: self.editor,
			resource_id: self.deployment,
		}
	}
}

/// A member with the given email, holding `role_bindings`.
fn member(
	user_id: Uuid,
	email: &str,
	is_owner: bool,
	role_bindings: Vec<RoleBindingGrant>,
) -> WorkspaceMember {
	WorkspaceMember {
		user: WithId::new(
			user_id,
			WorkspaceUserInfo {
				first_name: "Grace".to_string(),
				last_name: "Hopper".to_string(),
				email: email.to_string(),
			},
		),
		role_bindings,
		is_owner,
	}
}

/// Mount the members of the workspace: its owner, and [`EMAIL`] holding
/// `role_bindings`.
async fn mount_members(server: &MockServer, ids: &Ids, role_bindings: Vec<RoleBindingGrant>) {
	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(setup::success_list(
			ListUsersInWorkspaceResponse {
				users: vec![
					member(ids.owner, "owner@example.com", true, vec![]),
					member(ids.member, EMAIL, false, role_bindings),
				],
			},
			2,
		))
		.mount(server)
		.await;
}

/// Mount what a binding is looked up and named with: the two roles, the
/// deployment `--on` names, and the names of resources.
async fn mount_names(server: &MockServer, ids: &Ids) {
	let deployment = ids.deployment;

	mount_roles(
		server,
		ids.workspace,
		vec![
			WithId::new(ids.editor, role(ROLE_NAME, false)),
			WithId::new(ids.viewer, role(VIEWER, true)),
		],
	)
	.await;
	mount_deployment_list(
		server,
		ids.workspace,
		vec![WithId::new(
			ids.deployment,
			external_deployment(DEPLOYMENT_NAME, setup::uuid(7), setup::uuid(8), "1.27"),
		)],
	)
	.await;
	setup::mount_resources_info(server, ids.workspace, move |id| {
		(id == deployment).then(|| ResourceInfo {
			name: DEPLOYMENT_NAME.to_string(),
			resource_type: ResourceType::Deployment,
		})
	})
	.await;
}

/// Mount `POST /workspace/{id}/rbac/user/{user_id}`, which replaces every
/// role the member holds.
async fn mount_update(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(ids.route()))
		.respond_with(setup::success(UpdateUserRolesInWorkspaceResponse))
		.mount(server)
		.await;
}

/// The roles the one update of the member left them with.
async fn roles_sent(server: &MockServer, ids: &Ids) -> Vec<RoleBindingGrant> {
	setup::sole_body::<UpdateUserRolesInWorkspaceRequest>(server, "POST", &ids.route())
		.await
		.roles
}
