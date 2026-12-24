//! `patr service-accounts`.

use super::*;

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;

	setup::mount_pages(server, &ids.list_route(), 45, |page| {
		ListServiceAccountsResponse {
			service_accounts: page
				.map(|index| {
					WithId::new(
						setup::uuid(0x100 + index),
						ServiceAccount {
							name: format!("account-{index}"),
							description: (index % 2 == 0).then(|| DESCRIPTION.to_string()),
						},
					)
				})
				.collect(),
		}
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["service-accounts"])
		.await
		.expect("listing service accounts failed");

	assert_eq!(
		setup::pages_read(server, &ids.list_route()).await,
		["0", "1", "2"]
	);
	assert_eq!(
		output.json["serviceAccounts"].as_array().map(Vec::len),
		Some(45)
	);

	let row = output
		.text
		.lines()
		.find(|line| line.contains(" account-44 "))
		.unwrap_or_else(|| panic!("no row for the last service account in:\n{}", output.text));

	assert!(row.contains(DESCRIPTION), "{row}");
}
