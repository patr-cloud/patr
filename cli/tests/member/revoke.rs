//! `patr member revoke`.

use super::*;
use crate::terminal::{Key, Terminal};

/// What the member holds is read again once the confirmation is answered,
/// and sent back without the role.
#[tokio::test]
async fn sends_back_what_the_member_holds_without_the_role() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(
		server,
		&ids,
		vec![ids.viewer_on_workspace(), ids.editor_on_deployment()],
	)
	.await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"member",
			"revoke",
			EMAIL,
			"--role",
			ROLE_NAME,
			"--on",
			&format!("deployment/{DEPLOYMENT_NAME}"),
			"-y",
		],
	)
	.await
	.expect("revoking the role failed");

	assert_eq!(roles_sent(server, &ids).await, [ids.viewer_on_workspace()]);
	assert_eq!(
		setup::routes(server)
			.await
			.iter()
			.filter(|route| **route == format!("GET {}", ids.list_route()))
			.count(),
		2
	);
	assert_eq!(
		output.text,
		format!("Revoked {ROLE_NAME} on deployment {DEPLOYMENT_NAME} from the member `{EMAIL}`")
	);
}

#[tokio::test]
async fn refuses_a_role_the_member_does_not_hold() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"member",
			"revoke",
			EMAIL,
			"--role",
			ROLE_NAME,
			"--on",
			"workspace",
			"-y",
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!("the member `{EMAIL}` doesn't hold {ROLE_NAME} on workspace")
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&[
			"member",
			"revoke",
			EMAIL,
			"--role",
			VIEWER,
			"--on",
			"workspace",
		],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the role was revoked without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, the role to revoke is picked from the ones the member
/// holds, and the confirmation is asked after it.
#[tokio::test]
async fn asks_which_role_to_revoke_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(
		server,
		&ids,
		vec![ids.viewer_on_workspace(), ids.editor_on_deployment()],
	)
	.await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["member", "revoke", EMAIL]);
	let shown = terminal
		.sees("Role to revoke")
		.sees(&format!("{ROLE_NAME} on deployment {DEPLOYMENT_NAME}"))
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("Are you sure you want to revoke")
		.answers("y")
		.ends();

	assert_eq!(roles_sent(server, &ids).await, [ids.viewer_on_workspace()]);
	assert!(
		shown.contains(&format!(
			"Revoked {ROLE_NAME} on deployment {DEPLOYMENT_NAME} from the member `{EMAIL}`"
		)),
		"{shown}"
	);
}
