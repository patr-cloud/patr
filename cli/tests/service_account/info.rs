//! `patr service-account info`.

use super::*;

#[tokio::test]
async fn prints_the_roles_the_account_holds() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(
		server,
		&ids,
		vec![ids.viewer_on_workspace(), ids.editor_on_deployment()],
	)
	.await;
	mount_names(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["service-account", "info", ACCOUNT_NAME],
	)
	.await
	.expect("service-account info failed");

	for shown in [
		ACCOUNT_NAME,
		DESCRIPTION,
		&ids.account.to_string(),
		&format!("{VIEWER} on workspace"),
		&format!("{ROLE_NAME} on deployment {DEPLOYMENT_NAME}"),
	] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["name"], ACCOUNT_NAME);
	assert_eq!(
		output.json["roleBindings"].as_array().map(Vec::len),
		Some(2)
	);
}

/// Someone who can't view the roles of the workspace still sees what the
/// service account holds, by the ID of each role. A resource the API doesn't
/// name, because it is gone or can't be viewed, is shown by its ID too.
#[tokio::test]
async fn shows_ids_for_what_it_cannot_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.editor_on_deployment()]).await;
	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}/rbac/role", ids.workspace)))
		.respond_with(setup::error(ErrorType::Unauthorized))
		.mount(server)
		.await;
	setup::mount_resources_info(server, ids.workspace, |_| None).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["service-account", "info", &ids.account.to_string()],
	)
	.await
	.expect("service-account info failed");

	assert!(
		output.text.contains(&format!(
			"role ID `{}` on resource ID `{}`",
			ids.editor, ids.deployment
		)),
		"{}",
		output.text
	);
}
