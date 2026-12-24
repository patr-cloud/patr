//! `patr registry create`.

use super::*;
use crate::terminal::{Key, Terminal};

#[tokio::test]
async fn creates_the_repository() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/container-registry", ids.workspace);

	Mock::given(method("POST"))
		.and(path(route.as_str()))
		.respond_with(setup::success(CreateContainerRepositoryResponse {
			id: WithId::from(ids.repository),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "create", REPOSITORY_NAME],
	)
	.await
	.expect("creating the repository failed");

	assert_eq!(
		setup::sole_body::<CreateContainerRepositoryRequest>(server, "POST", &route)
			.await
			.name,
		REPOSITORY_NAME
	);
	assert_eq!(
		output.text,
		format!(
			"Repository `{REPOSITORY_NAME}` created with ID `{}`",
			ids.repository
		)
	);
	assert_eq!(output.json["id"], ids.repository.to_string());
}

/// On a terminal, a required input that isn't given is asked for with what
/// its flag is described as.
#[tokio::test]
async fn asks_for_the_name_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("/workspace/{}/container-registry", ids.workspace);

	Mock::given(method("POST"))
		.and(path(route.as_str()))
		.respond_with(setup::success(CreateContainerRepositoryResponse {
			id: WithId::from(ids.repository),
		}))
		.mount(server)
		.await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["registry", "create"]);
	let shown = terminal
		.sees("The name of the repository")
		.answers(REPOSITORY_NAME)
		.ends();

	assert_eq!(
		setup::sole_body::<CreateContainerRepositoryRequest>(server, "POST", &route)
			.await
			.name,
		REPOSITORY_NAME
	);
	assert!(
		shown.contains(&format!("Repository `{REPOSITORY_NAME}` created")),
		"{shown}"
	);
}

/// Leaving a required input unanswered ends the command.
#[tokio::test]
async fn escape_on_a_required_input_aborts() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["registry", "create"]);
	let shown = terminal
		.sees("The name of the repository")
		.presses(Key::Escape)
		.ends();

	assert!(shown.contains("Aborted."), "{shown}");
	setup::assert_no_writes(server).await;
}
