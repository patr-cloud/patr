//! `patr secrets`.

use super::*;

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;

	setup::mount_pages(server, &ids.list_route(), 45, |page| {
		ListSecretsForWorkspaceResponse {
			secrets: page
				.map(|index| {
					WithId::new(
						setup::uuid(0x100 + index),
						secret(&format!("secret-{index}")),
					)
				})
				.collect(),
		}
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["secrets"])
		.await
		.expect("listing secrets failed");

	assert_eq!(
		setup::pages_read(server, &ids.list_route()).await,
		["0", "1", "2"]
	);
	assert_eq!(output.json["secrets"].as_array().map(Vec::len), Some(45));
	assert!(output.text.contains("secret-44"), "{}", output.text);
}
