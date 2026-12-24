//! `patr member grant`, and through it what `--on` takes.

use super::*;
use crate::terminal::{Key, Terminal};

/// The API replaces every role a member holds, so the ones they hold already
/// are sent back with the new one.
#[tokio::test]
async fn adds_the_role_to_the_ones_the_member_holds() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"member",
			"grant",
			EMAIL,
			"--role",
			ROLE_NAME,
			"--on",
			&format!("deployment/{DEPLOYMENT_NAME}"),
		],
	)
	.await
	.expect("granting the role failed");

	assert_eq!(
		roles_sent(server, &ids).await,
		[ids.viewer_on_workspace(), ids.editor_on_deployment()]
	);
	assert_eq!(
		output.text,
		format!("Granted {ROLE_NAME} on deployment {DEPLOYMENT_NAME} to the member `{EMAIL}`")
	);
}

#[tokio::test]
async fn changes_nothing_for_a_role_the_member_holds_already() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["member", "grant", EMAIL, "-r", VIEWER, "--on", "workspace"],
	)
	.await
	.expect("granting the role failed");

	assert_eq!(
		output.text,
		format!("The member `{EMAIL}` already holds {VIEWER} on workspace")
	);
	setup::assert_no_writes(server).await;
}

/// `--on` takes `workspace` for all of it, or the ID of a resource as it is.
#[tokio::test]
async fn takes_the_whole_workspace_or_the_id_of_a_resource() {
	let ids = Ids::new();

	for (on, resource_id) in [
		("workspace".to_string(), ids.workspace),
		(ids.deployment.to_string(), ids.deployment),
	] {
		let server = setup::reset().await;

		mount_members(server, &ids, vec![]).await;
		mount_names(server, &ids).await;
		mount_update(server, &ids).await;

		setup::run(
			setup::state(ids.workspace),
			&["member", "grant", EMAIL, "--role", ROLE_NAME, "--on", &on],
		)
		.await
		.expect("granting the role failed");

		assert_eq!(
			roles_sent(server, &ids).await,
			[RoleBindingGrant {
				role_id: ids.editor,
				resource_id,
			}]
		);
	}
}

#[tokio::test]
async fn refuses_what_on_does_not_take() {
	let ids = Ids::new();

	for (on, message) in [
		(
			"bucket/photos",
			"--on: `bucket` isn't a type of resource. Use one of deployment, runner, \
			 repository, secret, domain or managed-url",
		),
		(
			"everything",
			"--on: `everything` isn't `workspace`, a resource written as TYPE/NAME, or the ID \
			 of a resource. TYPE is one of deployment, runner, repository, secret, domain or \
			 managed-url",
		),
	] {
		let server = setup::reset().await;

		mount_members(server, &ids, vec![]).await;
		mount_names(server, &ids).await;

		let error = setup::run(
			setup::state(ids.workspace),
			&["member", "grant", EMAIL, "--role", ROLE_NAME, "--on", on],
		)
		.await
		.unwrap_err();

		assert_eq!(error.to_string(), message);
		setup::assert_no_writes(server).await;
	}
}

#[tokio::test]
async fn needs_the_member_the_role_and_what_it_is_on() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let result = setup::run_unattended(setup::state(ids.workspace), &["member", "grant"]).await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|flag| flag.flag.as_str()).eq(["<MEMBER>", "--role", "--on"])
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, what isn't given is asked for: the member, on a list
/// without the owner, the role, and what to grant it on, which is the whole
/// workspace or a type of resource and then one of that type.
#[tokio::test]
async fn asks_for_the_member_the_role_and_the_resource_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_members(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["member", "grant"]);
	let shown = terminal
		.sees("? Member")
		.presses(Key::Enter)
		.sees("? Role")
		.presses(Key::Enter)
		.sees("Grant it on")
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("? Deployment")
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		roles_sent(server, &ids).await,
		[ids.viewer_on_workspace(), ids.editor_on_deployment()]
	);
	assert!(
		shown.contains(&format!(
			"Granted {ROLE_NAME} on deployment {DEPLOYMENT_NAME} to the member `{EMAIL}`"
		)),
		"{shown}"
	);
}
