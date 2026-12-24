//! `patr workspace rename`.

use super::*;

#[tokio::test]
async fn renames_the_workspace_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}", ids.other);

	mount_workspaces(server, &ids).await;
	Mock::given(method("PATCH"))
		.and(path(route.as_str()))
		.respond_with(setup::success(UpdateWorkspaceInfoResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "rename", OTHER_NAME, "renamed"],
	)
	.await
	.expect("renaming the workspace failed");

	assert_eq!(
		setup::sole_body::<UpdateWorkspaceInfoRequest>(server, "PATCH", &route)
			.await
			.name,
		"renamed"
	);
	assert_eq!(output.text, "Renamed the workspace to `renamed`");
}
