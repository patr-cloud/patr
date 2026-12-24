//! `patr registry image list`.

use super::*;

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("{}/manifest", ids.route());

	mount_repository(server, &ids).await;
	setup::mount_pages(server, &route, 45, |page| {
		ListContainerRepositoryManifestsResponse {
			manifests: page
				.map(|index| manifest(&format!("sha256:{index:064x}"), &[&format!("v{index}")]))
				.collect(),
		}
	})
	.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "image", "list", "-r", REPOSITORY_NAME],
	)
	.await
	.expect("listing images failed");

	assert_eq!(setup::pages_read(server, &route).await, ["0", "1", "2"]);
	assert_eq!(output.json["manifests"].as_array().map(Vec::len), Some(45));

	let row = output
		.text
		.lines()
		.find(|line| line.contains(&format!("sha256:{:064x}", 44)))
		.unwrap_or_else(|| panic!("no row for the last image in:\n{}", output.text));

	for shown in ["5.00 MiB", "linux/arm64", "v44"] {
		assert!(row.contains(shown), "{row}");
	}
}
