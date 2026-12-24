//! `patr service-account grant`.

use super::*;
use crate::terminal::{Key, Terminal};

/// The API replaces the whole service account, so its name, its description
/// and the roles it holds already are sent back with the new one.
#[tokio::test]
async fn adds_the_role_and_sends_the_rest_back() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"grant",
			ACCOUNT_NAME,
			"--role",
			ROLE_NAME,
			"--on",
			&format!("deployment/{DEPLOYMENT_NAME}"),
		],
	)
	.await
	.expect("granting the role failed");

	assert_eq!(
		update_sent(server, &ids).await,
		UpdateServiceAccountRequest {
			service_account: account(),
			role_bindings: vec![ids.viewer_on_workspace(), ids.editor_on_deployment()],
		}
	);
	assert_eq!(
		output.text,
		format!(
			"Granted {ROLE_NAME} on deployment {DEPLOYMENT_NAME} to the service account \
			 `{ACCOUNT_NAME}`"
		)
	);
}

#[tokio::test]
async fn changes_nothing_for_a_role_the_account_holds_already() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"grant",
			ACCOUNT_NAME,
			"-r",
			VIEWER,
			"--on",
			"workspace",
		],
	)
	.await
	.expect("granting the role failed");

	assert_eq!(
		output.text,
		format!("The service account `{ACCOUNT_NAME}` already holds {VIEWER} on workspace")
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn needs_the_account_the_role_and_what_it_is_on() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let result =
		setup::run_unattended(setup::state(ids.workspace), &["service-account", "grant"]).await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|flag| flag.flag.as_str()).eq(["<ACCOUNT>", "--role", "--on"])
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn asks_for_the_account_the_role_and_the_resource_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.editor_on_deployment()]).await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["service-account", "grant"]);
	let shown = terminal
		.sees("? Service account")
		.presses(Key::Enter)
		.sees("? Role")
		.presses(Key::Enter)
		.sees("Grant it on")
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		update_sent(server, &ids).await.role_bindings,
		[
			ids.editor_on_deployment(),
			RoleBindingGrant {
				role_id: ids.editor,
				resource_id: ids.workspace,
			}
		]
	);
	assert!(
		shown.contains(&format!(
			"Granted {ROLE_NAME} on workspace to the service account `{ACCOUNT_NAME}`"
		)),
		"{shown}"
	);
}
