//! `patr secret delete`.

use super::*;
use crate::terminal::Terminal;

#[tokio::test]
async fn deletes_the_secret_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteSecretResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["secret", "delete", SECRET_NAME, "-y"],
	)
	.await
	.expect("deleting the secret failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET {}", ids.list_route()),
			format!("GET {}", ids.route()),
			format!("DELETE {}", ids.route()),
		]
	);
	assert_eq!(
		output.text,
		format!("Deleted secret `{SECRET_NAME}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["secret", "delete", SECRET_NAME],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the secret was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, the confirmation is a question that names the secret and
/// the workspace, and declining it deletes nothing.
#[tokio::test]
async fn asks_for_the_confirmation_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let question = format!(
		"Are you sure you want to delete the secret `{SECRET_NAME}` from the workspace `{}`?",
		setup::WORKSPACE_NAME
	);

	mount_secret(server, &ids).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteSecretResponse))
		.mount(server)
		.await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["secret", "delete", SECRET_NAME],
	);
	let shown = terminal.sees(&question).answers("n").ends();

	assert!(shown.contains("Aborted."), "{shown}");
	setup::assert_no_writes(server).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["secret", "delete", SECRET_NAME],
	);
	let shown = terminal.sees(&question).answers("y").ends();

	assert!(
		shown.contains(&format!("Deleted secret `{SECRET_NAME}` successfully")),
		"{shown}"
	);
}
