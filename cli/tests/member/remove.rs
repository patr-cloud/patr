//! `patr member remove`.

use wiremock::matchers::query_param;

use super::*;
use crate::terminal::{Key, Terminal};

#[tokio::test]
async fn removes_the_member_given_by_email() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![]).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.and(query_param("cancelInvites", "false"))
		.respond_with(setup::success(RemoveUserFromWorkspaceResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["member", "remove", EMAIL, "-y"],
	)
	.await
	.expect("removing the member failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET {}", ids.list_route()),
			format!("DELETE {}", ids.route()),
		]
	);
	assert_eq!(
		output.text,
		format!("Removed member `{EMAIL}` from the workspace successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![]).await;

	let result =
		setup::run_unattended(setup::state(ids.workspace), &["member", "remove", EMAIL]).await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the member was removed without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, the member is picked from a list without the owner, who
/// can't be removed, and a confirmation that is declined removes nobody.
#[tokio::test]
async fn asks_which_member_and_confirms_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![]).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(RemoveUserFromWorkspaceResponse))
		.mount(server)
		.await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["member", "remove"]);
	let shown = terminal
		.sees("? Member")
		.presses(Key::Enter)
		.sees(&format!("remove the member `{EMAIL}`"))
		.answers("n")
		.ends();

	assert!(shown.contains("Aborted."), "{shown}");
	setup::assert_no_writes(server).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["member", "remove"]);
	let shown = terminal
		.sees("? Member")
		.presses(Key::Enter)
		.sees(&format!("remove the member `{EMAIL}`"))
		.answers("y")
		.ends();

	assert!(
		shown.contains(&format!("Removed member `{EMAIL}`")),
		"{shown}"
	);
	assert!(
		setup::routes(server)
			.await
			.contains(&format!("DELETE {}", ids.route()))
	);
}
