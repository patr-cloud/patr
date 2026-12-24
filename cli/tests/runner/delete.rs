//! `patr runner delete`.

use super::*;
use crate::setup;

#[tokio::test]
async fn deletes_the_runner_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(true, "0.1.0")).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteRunnerResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "delete", RUNNER_NAME, "-y"],
	)
	.await
	.expect("deleting the runner failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET {}", ids.list_route()),
			format!("GET {}", ids.route()),
			format!("DELETE {}", ids.route()),
		]
	);
	assert_eq!(
		output.text,
		format!("Deleted runner `{RUNNER_NAME}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(true, "0.1.0")).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["runner", "delete", RUNNER_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the runner was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
