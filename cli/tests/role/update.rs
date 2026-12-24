//! `patr role update`.

use super::*;
use crate::terminal::{Key, Terminal};

/// The API replaces the whole role, so what isn't given is sent back as it
/// is.
#[tokio::test]
async fn changes_the_name_and_keeps_the_rest() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["role", "update", ROLE_NAME, "--name", "Maintainer"],
	)
	.await
	.expect("updating the role failed");

	assert_eq!(
		setup::sole_body::<UpdateRoleRequest>(server, "PATCH", &ids.route()).await,
		UpdateRoleRequest {
			role: role("Maintainer", false),
			permissions: BTreeSet::from([ids.view]),
		}
	);
	assert_eq!(output.text, "Updated role `Maintainer`");
}

#[tokio::test]
async fn adds_and_removes_permissions() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_permissions(server, &ids).await;
	mount_update(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"role",
			"update",
			ROLE_NAME,
			"-p",
			EDIT,
			"--remove-permission",
			VIEW,
		],
	)
	.await
	.expect("updating the role failed");

	assert_eq!(
		setup::sole_body::<UpdateRoleRequest>(server, "PATCH", &ids.route()).await,
		UpdateRoleRequest {
			role: role(ROLE_NAME, false),
			permissions: BTreeSet::from([ids.edit]),
		}
	);
}

#[tokio::test]
async fn clears_the_description() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_update(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&["role", "update", ROLE_NAME, "--clear-description"],
	)
	.await
	.expect("updating the role failed");

	assert_eq!(
		setup::sole_body::<UpdateRoleRequest>(server, "PATCH", &ids.route())
			.await
			.role
			.description,
		""
	);
}

#[tokio::test]
async fn refuses_a_permission_that_is_both_added_and_removed() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_permissions(server, &ids).await;

	let result = setup::run(
		setup::state(ids.workspace),
		&[
			"role",
			"update",
			ROLE_NAME,
			"-p",
			VIEW,
			"--remove-permission",
			VIEW,
		],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::InvalidInput(message)) if message.contains(VIEW)),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn refuses_a_built_in_role() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, true, &[ids.view]).await;

	let error = setup::run(
		setup::state(ids.workspace),
		&["role", "update", ROLE_NAME, "--name", "Maintainer"],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!("`{ROLE_NAME}` is a built-in role, which can't be changed")
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn needs_something_to_change() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;

	let error = setup::run_unattended(setup::state(ids.workspace), &["role", "update", ROLE_NAME])
		.await
		.unwrap_err();

	assert_eq!(
		error.to_string(),
		"nothing to update: pass --name, --description, --clear-description, --permission or \
		 --remove-permission"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, a role given with nothing to change is asked what to
/// change, with what it holds now to edit and its permissions ticked.
#[tokio::test]
async fn asks_what_to_change_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_permissions(server, &ids).await;
	mount_update(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["role", "update", ROLE_NAME]);
	let shown = terminal
		.sees("Name")
		.presses(Key::Enter)
		.sees("Description (empty for none)")
		.answers(" well")
		.sees("Permissions")
		.sees(EDIT)
		.presses(Key::Down)
		.presses(Key::Space)
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		setup::sole_body::<UpdateRoleRequest>(server, "PATCH", &ids.route()).await,
		UpdateRoleRequest {
			role: Role {
				description: format!("{DESCRIPTION} well"),
				..role(ROLE_NAME, false)
			},
			permissions: BTreeSet::from([ids.view, ids.edit]),
		}
	);
	assert!(
		shown.contains(&format!("Updated role `{ROLE_NAME}`")),
		"{shown}"
	);
}

#[tokio::test]
async fn sends_nothing_when_nothing_was_changed_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_role(server, &ids, false, &[ids.view]).await;
	mount_permissions(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["role", "update", ROLE_NAME]);
	let shown = terminal
		.sees("Name")
		.presses(Key::Enter)
		.sees("Description (empty for none)")
		.presses(Key::Enter)
		.sees("Permissions")
		.sees(EDIT)
		.presses(Key::Enter)
		.ends();

	assert!(shown.contains("nothing was changed"), "{shown}");
	setup::assert_no_writes(server).await;
}
