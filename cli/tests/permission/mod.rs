//! `patr permissions`.

use cli::prelude::*;
use models::api::workspace::rbac::{ListAllPermissionsResponse, Permission};
use wiremock::{
	Mock,
	matchers::{method, path},
};

use crate::setup;

#[tokio::test]
async fn lists_every_permission_with_what_it_allows() {
	let workspace_id = setup::uuid(1);
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!("/workspace/{workspace_id}/rbac/permission")))
		.respond_with(setup::success(ListAllPermissionsResponse {
			permissions: [
				("deployment.view", "See deployments"),
				("deployment.edit", "Change deployments"),
			]
			.into_iter()
			.enumerate()
			.map(|(index, (name, description))| {
				WithId::new(
					setup::uuid(0x100 + index),
					Permission {
						name: name.to_string(),
						description: description.to_string(),
					},
				)
			})
			.collect(),
		}))
		.mount(server)
		.await;

	let output = setup::run(setup::state(workspace_id), &["permissions"])
		.await
		.expect("listing permissions failed");

	for (name, description) in [
		("deployment.view", "See deployments"),
		("deployment.edit", "Change deployments"),
	] {
		let row = output
			.text
			.lines()
			.find(|line| line.contains(name))
			.unwrap_or_else(|| panic!("no row for `{name}` in:\n{}", output.text));

		assert!(row.contains(description), "{row}");
	}
	assert_eq!(output.json["permissions"].as_array().map(Vec::len), Some(2));
}
