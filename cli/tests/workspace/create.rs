//! `patr workspace create`.

use super::*;

#[tokio::test]
async fn creates_the_workspace() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("POST"))
		.and(path("/workspace"))
		.respond_with(setup::success(CreateWorkspaceResponse {
			id: WithId::from(ids.other),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.current),
		&["workspace", "create", OTHER_NAME],
	)
	.await
	.expect("creating the workspace failed");

	assert_eq!(
		setup::sole_body::<CreateWorkspaceRequest>(server, "POST", "/workspace")
			.await
			.name,
		OTHER_NAME
	);
	assert_eq!(
		output.text,
		format!("Workspace `{OTHER_NAME}` created with ID `{}`", ids.other)
	);
	assert_eq!(output.json["id"], ids.other.to_string());
	assert!(
		setup::saved_state().is_none(),
		"creating a workspace switched to it"
	);
}
