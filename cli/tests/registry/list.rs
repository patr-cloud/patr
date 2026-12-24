//! `patr registries`.

use super::*;

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/container-registry", ids.workspace);

	setup::mount_pages(server, &route, 45, |page| {
		ListContainerRepositoriesResponse {
			repositories: page
				.map(|index| {
					WithId::new(
						setup::uuid(0x100 + index),
						repository(&format!("repository-{index}")),
					)
				})
				.collect(),
		}
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["registries"])
		.await
		.expect("listing repositories failed");

	assert_eq!(setup::pages_read(server, &route).await, ["0", "1", "2"]);
	assert_eq!(
		output.json["repositories"].as_array().map(Vec::len),
		Some(45)
	);
	assert!(output.text.contains("repository-44"), "{}", output.text);
}
