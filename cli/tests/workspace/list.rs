//! `patr workspaces`.

use super::*;

#[tokio::test]
async fn names_the_owner_of_each_workspace() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_workspaces(server, &ids).await;
	Mock::given(method("GET"))
		.and(path(format!("/user/{}", ids.super_admin)))
		.respond_with(setup::success(GetUserDetailsResponse {
			basic_user_info: WithId::new(
				ids.super_admin,
				BasicUserInfo {
					first_name: "Ada".to_string(),
					last_name: "Lovelace".to_string(),
				},
			),
		}))
		.mount(server)
		.await;

	let output = setup::run(setup::state(ids.current), &["workspaces"])
		.await
		.expect("listing workspaces failed");

	for (id, name) in [
		(ids.current, setup::WORKSPACE_NAME),
		(ids.other, OTHER_NAME),
	] {
		let row = output
			.text
			.lines()
			.find(|line| line.contains(&id.to_string()))
			.unwrap_or_else(|| panic!("no row for `{name}` in:\n{}", output.text));

		assert!(row.contains(name) && row.contains("Ada Lovelace"), "{row}");
	}
	assert_eq!(output.json["workspaces"].as_array().map(Vec::len), Some(2));
}
