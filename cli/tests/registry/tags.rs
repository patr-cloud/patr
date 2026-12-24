//! `patr registry tags`.

use super::*;

#[tokio::test]
async fn reads_every_page_of_the_tags() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("{}/tag", ids.route());

	mount_repository(server, &ids).await;
	setup::mount_pages(server, &route, 45, |page| {
		ListContainerRepositoryTagsResponse {
			tags: page
				.map(|index| ContainerRepositoryTagAndDigestInfo {
					tag: format!("v{index}"),
					digest: format!("sha256:{index:064x}"),
					last_updated: OffsetDateTime::UNIX_EPOCH,
				})
				.collect(),
		}
	})
	.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "tags", REPOSITORY_NAME],
	)
	.await
	.expect("listing tags failed");

	assert_eq!(setup::pages_read(server, &route).await, ["0", "1", "2"]);
	assert_eq!(output.json["tags"].as_array().map(Vec::len), Some(45));

	let row = output
		.text
		.lines()
		.find(|line| line.contains(" v44 "))
		.unwrap_or_else(|| panic!("no row for `v44` in:\n{}", output.text));

	assert!(row.contains(&format!("sha256:{:064x}", 44)), "{row}");
}
