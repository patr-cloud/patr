//! `patr members`.

use super::*;

/// The names of the roles and of the resources are each asked for once, for
/// every row.
#[tokio::test]
async fn reads_every_page_and_asks_for_the_names_once() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_names(server, &ids).await;
	setup::mount_pages(server, &ids.list_route(), 45, {
		let ids = Ids::new();

		move |page| ListUsersInWorkspaceResponse {
			users: page
				.map(|index| {
					member(
						setup::uuid(0x100 + index),
						&format!("member-{index}@example.com"),
						index == 0,
						vec![ids.editor_on_deployment()],
					)
				})
				.collect(),
		}
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["members"])
		.await
		.expect("listing members failed");

	assert_eq!(
		setup::pages_read(server, &ids.list_route()).await,
		["0", "1", "2"]
	);

	let routes = setup::routes(server).await;

	for asked_once in [
		format!("GET /workspace/{}/rbac/role", ids.workspace),
		format!("POST /workspace/{}/resources-info", ids.workspace),
	] {
		assert_eq!(
			routes.iter().filter(|route| **route == asked_once).count(),
			1,
			"`{asked_once}` wasn't asked once: {routes:?}"
		);
	}
	assert_eq!(output.json["users"].as_array().map(Vec::len), Some(45));

	let binding = format!("{ROLE_NAME} on deployment {DEPLOYMENT_NAME}");
	let row = |email: &str| {
		output
			.text
			.lines()
			.find(|line| line.contains(email))
			.unwrap_or_else(|| panic!("no row for `{email}` in:\n{}", output.text))
	};

	assert!(row("member-0@example.com").contains("Owner"));
	assert!(row("member-44@example.com").contains(&binding));
}
