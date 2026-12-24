//! `patr registry create`.

use super::*;

#[tokio::test]
async fn creates_the_repository() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/container-registry", ids.workspace);

	Mock::given(method("POST"))
		.and(path(route.as_str()))
		.respond_with(setup::success(CreateContainerRepositoryResponse {
			id: WithId::from(ids.repository),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "create", REPOSITORY_NAME],
	)
	.await
	.expect("creating the repository failed");

	assert_eq!(
		setup::sole_body::<CreateContainerRepositoryRequest>(server, "POST", &route)
			.await
			.name,
		REPOSITORY_NAME
	);
	assert_eq!(
		output.text,
		format!(
			"Repository `{REPOSITORY_NAME}` created with ID `{}`",
			ids.repository
		)
	);
	assert_eq!(output.json["id"], ids.repository.to_string());
}
