//! `patr service-account update`.

use super::*;
use crate::terminal::{Key, Terminal};

/// The API replaces the whole service account, so its description and the
/// roles it holds are sent back as they are.
#[tokio::test]
async fn renames_the_account_and_keeps_the_rest() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"update",
			ACCOUNT_NAME,
			"--name",
			"deployer",
		],
	)
	.await
	.expect("updating the service account failed");

	assert_eq!(
		update_sent(server, &ids).await,
		UpdateServiceAccountRequest {
			service_account: ServiceAccount {
				name: "deployer".to_string(),
				description: Some(DESCRIPTION.to_string()),
			},
			role_bindings: vec![ids.viewer_on_workspace()],
		}
	);
	assert_eq!(
		output.text,
		"Updated service account `deployer` successfully"
	);
}

#[tokio::test]
async fn clears_the_description() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![]).await;
	mount_update(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"update",
			ACCOUNT_NAME,
			"--clear-description",
		],
	)
	.await
	.expect("updating the service account failed");

	assert_eq!(
		update_sent(server, &ids).await.service_account,
		ServiceAccount {
			name: ACCOUNT_NAME.to_string(),
			description: None,
		}
	);
}

#[tokio::test]
async fn needs_something_to_change() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![]).await;

	let error = setup::run_unattended(
		setup::state(ids.workspace),
		&["service-account", "update", ACCOUNT_NAME],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		"nothing to update: pass --name, --description or --clear-description"
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn asks_what_to_change_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_update(server, &ids).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["service-account", "update", ACCOUNT_NAME],
	);
	let shown = terminal
		.sees("Name")
		.answers("-2")
		.sees("Description (empty for none)")
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		update_sent(server, &ids).await,
		UpdateServiceAccountRequest {
			service_account: ServiceAccount {
				name: format!("{ACCOUNT_NAME}-2"),
				description: Some(DESCRIPTION.to_string()),
			},
			role_bindings: vec![ids.viewer_on_workspace()],
		}
	);
	assert!(
		shown.contains(&format!("Updated service account `{ACCOUNT_NAME}-2`")),
		"{shown}"
	);
}
