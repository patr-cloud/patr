//! `patr runner rename`.

use super::*;
use crate::setup;

#[tokio::test]
async fn renames_the_runner_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_runner(server, &ids, runner(true, "0.1.0")).await;
	Mock::given(method("PATCH"))
		.and(path(ids.route()))
		.respond_with(setup::success(UpdateRunnerResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["runner", "rename", RUNNER_NAME, "prod-2"],
	)
	.await
	.expect("renaming the runner failed");

	assert_eq!(
		setup::sole_body::<UpdateRunnerRequest>(server, "PATCH", &ids.route())
			.await
			.name,
		"prod-2"
	);
	assert!(output.text.contains("to `prod-2`"), "{}", output.text);
}
