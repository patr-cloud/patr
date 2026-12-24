//! `patr domain add`.

use super::*;

#[tokio::test]
async fn adds_the_domain_in_lowercase_and_says_how_to_verify_it() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("POST"))
		.and(path(ids.list_route()))
		.respond_with(setup::success(AddDomainToWorkspaceResponse {
			id: WithId::from(ids.domain),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["domain", "add", "Example.COM"],
	)
	.await
	.expect("adding the domain failed");

	assert_eq!(
		setup::sole_body::<AddDomainToWorkspaceRequest>(server, "POST", &ids.list_route())
			.await
			.domain,
		DOMAIN_NAME
	);
	assert!(
		output.text.starts_with(&format!(
			"Domain `{DOMAIN_NAME}` added with ID `{}`",
			ids.domain
		)),
		"{}",
		output.text
	);
	for step in ids.steps() {
		assert!(output.text.contains(&step), "{}", output.text);
	}
	assert_eq!(output.json["id"], ids.domain.to_string());
}
