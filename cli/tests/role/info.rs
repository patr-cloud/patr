//! `patr role info`.

use models::api::workspace::{
	ResourceInfo,
	rbac::user::WorkspaceUserInfo,
	service_account::ServiceAccount,
};

use super::*;

/// A permission the API no longer lists is shown by its ID, and so is a
/// resource whose name isn't known.
#[tokio::test]
async fn names_the_permissions_it_grants_and_everyone_who_holds_it() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let (gone_permission, deployment, gone_resource) =
		(setup::uuid(5), setup::uuid(6), setup::uuid(7));

	mount_role(server, &ids, false, &[ids.view, gone_permission]).await;
	mount_permissions(server, &ids).await;
	Mock::given(method("GET"))
		.and(path(format!("{}/bindings", ids.route())))
		.respond_with(setup::success(ListRoleBindingsResponse {
			bindings: vec![
				RoleBinding {
					actor: WithId::new(
						setup::uuid(8),
						WorkspaceActor::User(WorkspaceUserInfo {
							first_name: "Ada".to_string(),
							last_name: "Lovelace".to_string(),
							email: "ada@example.com".to_string(),
						}),
					),
					resource_id: ids.workspace,
				},
				RoleBinding {
					actor: WithId::new(
						setup::uuid(9),
						WorkspaceActor::ServiceAccount(ServiceAccount {
							name: "ci".to_string(),
							description: None,
						}),
					),
					resource_id: deployment,
				},
				RoleBinding {
					actor: WithId::new(
						setup::uuid(9),
						WorkspaceActor::ServiceAccount(ServiceAccount {
							name: "ci".to_string(),
							description: None,
						}),
					),
					resource_id: gone_resource,
				},
			],
		}))
		.mount(server)
		.await;
	setup::mount_resources_info(server, ids.workspace, move |id| {
		(id == deployment).then(|| ResourceInfo {
			name: "web".to_string(),
			resource_type: ResourceType::Deployment,
		})
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["role", "info", ROLE_NAME])
		.await
		.expect("role info failed");

	for shown in [
		ROLE_NAME,
		DESCRIPTION,
		"Custom",
		VIEW,
		&format!("permission ID `{gone_permission}`"),
		"member ada@example.com on workspace",
		"service account ci on deployment web",
		&format!("service account ci on resource ID `{gone_resource}`"),
	] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert!(!output.text.contains(EDIT), "{}", output.text);
	assert_eq!(output.json["name"], ROLE_NAME);
	assert_eq!(output.json["bindings"].as_array().map(Vec::len), Some(3));
}
