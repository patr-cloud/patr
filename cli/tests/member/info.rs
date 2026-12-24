//! `patr member info`.

use super::*;
use crate::terminal::{Key, Terminal};

/// The API has no username, so a member is given by their email, in any
/// case, or by their user ID, and found in the list of members.
#[tokio::test]
async fn prints_the_roles_a_member_holds() {
	let ids = Ids::new();

	for given in [EMAIL.to_uppercase(), ids.member.to_string()] {
		let server = setup::reset().await;

		mount_members(
			server,
			&ids,
			vec![ids.viewer_on_workspace(), ids.editor_on_deployment()],
		)
		.await;
		mount_names(server, &ids).await;

		let output = setup::run(setup::state(ids.workspace), &["member", "info", &given])
			.await
			.expect("member info failed");

		for shown in [
			EMAIL,
			"Grace Hopper",
			&ids.member.to_string(),
			&format!("{VIEWER} on workspace"),
			&format!("{ROLE_NAME} on deployment {DEPLOYMENT_NAME}"),
		] {
			assert!(output.text.contains(shown), "{}", output.text);
		}
		assert_eq!(output.json["email"], EMAIL);
		assert_eq!(output.json["isOwner"], false);
	}
}

#[tokio::test]
async fn says_the_owner_has_access_to_everything() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![]).await;
	mount_names(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["member", "info", "owner@example.com"],
	)
	.await
	.expect("member info failed");

	assert!(
		output
			.text
			.contains("Yes, with access to everything in the workspace"),
		"{}",
		output.text
	);
}

#[tokio::test]
async fn someone_who_is_not_a_member_is_not_found() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![]).await;

	let result = setup::run(
		setup::state(ids.workspace),
		&["member", "info", "nobody@example.com"],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::NotFound { kind, name })
				if kind == "member" && name == "nobody@example.com"
		),
		"{result:?}"
	);
}

/// On a terminal, the member is picked from a list, which has the owner too.
#[tokio::test]
async fn asks_which_member_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![]).await;
	mount_names(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["member", "info"]);
	let shown = terminal
		.sees("? Member")
		.sees(EMAIL)
		.presses(Key::Enter)
		.ends();

	for expected in [
		"owner@example.com",
		"Yes, with access to everything in the workspace",
	] {
		assert!(shown.contains(expected), "{shown}");
	}
}
