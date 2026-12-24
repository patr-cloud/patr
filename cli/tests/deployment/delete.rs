//! `patr deployment delete`.

use super::*;

/// The path of the deployment in the API.
fn route(ids: &Ids) -> String {
	format!("/workspace/{}/deployment/{}", ids.workspace, ids.deployment)
}

#[tokio::test]
async fn deletes_the_deployment_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info(true)).await;
	Mock::given(method("DELETE"))
		.and(path(route(&ids)))
		.respond_with(setup::success(DeleteDeploymentResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["deployment", "delete", DEPLOYMENT_NAME, "-y"],
	)
	.await
	.expect("deleting the deployment failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET /workspace/{}/deployment", ids.workspace),
			format!("GET {}", route(&ids)),
			format!("DELETE {}", route(&ids)),
		]
	);
	assert_eq!(
		output.text,
		format!("Deleted deployment `{DEPLOYMENT_NAME}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_lookups(server, &ids, runner_info(true)).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["deployment", "delete", DEPLOYMENT_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the deployment was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
