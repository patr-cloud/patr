//! Tests for the `patr service-account` commands.

pub mod create;
pub mod delete;
pub mod grant;
pub mod info;
pub mod list;
pub mod regenerate_token;
pub mod revoke;
pub mod update;

use cli::prelude::*;
use models::api::workspace::{ResourceInfo, rbac::user::RoleBindingGrant, service_account::*};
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

/// The service account the tests work on.
const ACCOUNT_NAME: &str = "ci";
/// What [`ACCOUNT_NAME`] is for.
const DESCRIPTION: &str = "Deploys from CI";
/// The token the API hands out for it.
const TOKEN: &str = "patr_sa_a-new-token";
/// A role the service account holds on the whole workspace.
const VIEWER: &str = "Viewer";
/// The deployment [`ROLE_NAME`] is granted on.
const DEPLOYMENT_NAME: &str = "web";

/// The IDs the service account tests use.
struct Ids {
	workspace: Uuid,
	account: Uuid,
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
			account: setup::uuid(2),
			editor: setup::uuid(3),
			viewer: setup::uuid(4),
			deployment: setup::uuid(5),
		}
	}

	/// The path of the workspace's service accounts in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/service-account", self.workspace)
	}

	/// The path of the service account in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.account)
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

/// The service account named [`ACCOUNT_NAME`].
fn account() -> ServiceAccount {
	ServiceAccount {
		name: ACCOUNT_NAME.to_string(),
		description: Some(DESCRIPTION.to_string()),
	}
}

/// Mount [`ACCOUNT_NAME`], holding `role_bindings`: the list it is looked up
/// in by name, and the service account itself.
async fn mount_account(server: &MockServer, ids: &Ids, role_bindings: Vec<RoleBindingGrant>) {
	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(setup::success_list(
			ListServiceAccountsResponse {
				service_accounts: vec![WithId::new(ids.account, account())],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(setup::success(GetServiceAccountInfoResponse {
			service_account: WithId::new(ids.account, account()),
			role_bindings,
		}))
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
			external_deployment(DEPLOYMENT_NAME, setup::uuid(6), setup::uuid(7), "1.27"),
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

/// Mount `PATCH /workspace/{id}/service-account/{service_account_id}`, which
/// replaces the whole service account, roles included.
async fn mount_update(server: &MockServer, ids: &Ids) {
	Mock::given(method("PATCH"))
		.and(path(ids.route()))
		.respond_with(setup::success(UpdateServiceAccountResponse))
		.mount(server)
		.await;
}

/// What the one update of the service account sent.
async fn update_sent(server: &MockServer, ids: &Ids) -> UpdateServiceAccountRequest {
	setup::sole_body::<UpdateServiceAccountRequest>(server, "PATCH", &ids.route()).await
}
