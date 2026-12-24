//! `patr roles`.

use super::*;

#[tokio::test]
async fn reads_every_page() {
	let ids = Ids::new();
	let server = setup::reset().await;

	setup::mount_pages(server, &ids.list_route(), 45, |page| ListAllRolesResponse {
		roles: page
			.map(|index| {
				WithId::new(
					setup::uuid(0x100 + index),
					role(&format!("role-{index}"), index % 2 == 0),
				)
			})
			.collect(),
	})
	.await;

	let output = setup::run(setup::state(ids.workspace), &["roles"])
		.await
		.expect("listing roles failed");

	assert_eq!(
		setup::pages_read(server, &ids.list_route()).await,
		["0", "1", "2"]
	);
	assert_eq!(output.json["roles"].as_array().map(Vec::len), Some(45));

	for (name, kind) in [("role-43", "Custom"), ("role-44", "Built-in")] {
		let row = output
			.text
			.lines()
			.find(|line| line.contains(&format!(" {name} ")))
			.unwrap_or_else(|| panic!("no row for `{name}` in:\n{}", output.text));

		assert!(row.contains(kind), "{row}");
	}
}
