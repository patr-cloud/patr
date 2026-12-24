//! `patr domains`.

use super::*;

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;

	setup::mount_pages(server, &ids.list_route(), 45, |page| {
		ListDomainsInWorkspaceResponse {
			domains: page
				.map(|index| {
					WithId::new(
						setup::uuid(0x100 + index),
						domain(&format!("domain-{index}.example.com"), index % 2 == 0),
					)
				})
				.collect(),
		}
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["domains"])
		.await
		.expect("listing domains failed");

	assert_eq!(
		setup::pages_read(server, &ids.list_route()).await,
		["0", "1", "2"]
	);
	assert_eq!(output.json["domains"].as_array().map(Vec::len), Some(45));

	for (name, label) in [
		("domain-43.example.com", "❌ Unverified"),
		("domain-44.example.com", "✅ Verified"),
	] {
		let row = output
			.text
			.lines()
			.find(|line| line.contains(name))
			.unwrap_or_else(|| panic!("no row for `{name}` in:\n{}", output.text));

		assert!(row.contains(label), "{row}");
	}
}
