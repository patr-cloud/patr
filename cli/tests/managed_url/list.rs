//! `patr managed-urls`.

use super::*;

/// The URLs they serve and the names of their deployments are each asked for
/// once, for every row.
#[tokio::test]
async fn reads_every_page_and_asks_for_the_names_once() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let deployment = ids.deployment;

	setup::mount_pages(server, &ids.list_route(), 45, {
		let ids = Ids::new();

		move |page| ListManagedURLResponse {
			urls: page
				.map(|index| {
					WithId::new(
						setup::uuid(0x100 + index),
						ids.managed_url(ids.proxy_deployment()),
					)
				})
				.collect(),
		}
	})
	.await;
	setup::mount_resources_info(server, ids.workspace, move |id| {
		Some(
			if id == deployment {
				ResourceInfo {
					name: DEPLOYMENT_NAME.to_string(),
					resource_type: ResourceType::Deployment,
				}
			} else {
				ResourceInfo {
					name: format!("url-of-{id}"),
					resource_type: ResourceType::ManagedURL,
				}
			},
		)
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["managed-urls"])
		.await
		.expect("listing managed URLs failed");

	assert_eq!(
		setup::pages_read(server, &ids.list_route()).await,
		["0", "1", "2"]
	);
	assert_eq!(
		setup::routes(server)
			.await
			.iter()
			.filter(|route| **route == format!("POST {}", ids.names_route()))
			.count(),
		2
	);
	assert_eq!(output.json["urls"].as_array().map(Vec::len), Some(45));

	let last = setup::uuid(0x100 + 44);
	let row = output
		.text
		.lines()
		.find(|line| line.contains(&format!("url-of-{last}")))
		.unwrap_or_else(|| panic!("no row for the last managed URL in:\n{}", output.text));

	for shown in [
		&last.to_string(),
		&format!("proxy to deployment {DEPLOYMENT_NAME}:8080"),
		"✅ Active",
	] {
		assert!(row.contains(shown), "{row}");
	}
}
