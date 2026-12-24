//! `patr domain delete`.

use super::*;

#[tokio::test]
async fn deletes_the_domain_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_domain(server, &ids, true).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteDomainInWorkspaceResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["domain", "delete", DOMAIN_NAME, "-y"],
	)
	.await
	.expect("deleting the domain failed");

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
		format!("Deleted domain `{DOMAIN_NAME}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_domain(server, &ids, true).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["domain", "delete", DOMAIN_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the domain was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
