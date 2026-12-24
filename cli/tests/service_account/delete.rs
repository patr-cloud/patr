//! `patr service-account delete`.

use super::*;

#[tokio::test]
async fn deletes_the_account_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![]).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteServiceAccountResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["service-account", "delete", ACCOUNT_NAME, "-y"],
	)
	.await
	.expect("deleting the service account failed");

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
		format!("Deleted service account `{ACCOUNT_NAME}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![]).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["service-account", "delete", ACCOUNT_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the service account was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
