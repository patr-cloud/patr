//! `patr role create`.

use super::*;
use crate::terminal::{Key, Terminal};

/// Mount `POST /workspace/{id}/rbac/role`.
async fn mount_create(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(ids.list_route()))
		.respond_with(setup::success(CreateNewRoleResponse {
			id: WithId::from(ids.role),
		}))
		.mount(server)
		.await;
}

#[tokio::test]
async fn creates_the_role_with_the_permissions_given_by_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_permissions(server, &ids).await;
	mount_create(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"role",
			"create",
			ROLE_NAME,
			"--description",
			DESCRIPTION,
			"-p",
			&format!("{VIEW},{EDIT}"),
		],
	)
	.await
	.expect("creating the role failed");

	assert_eq!(
		setup::sole_body::<CreateNewRoleRequest>(server, "POST", &ids.list_route()).await,
		CreateNewRoleRequest {
			role: role(ROLE_NAME, false),
			permissions: BTreeSet::from([ids.view, ids.edit]),
		}
	);
	assert_eq!(
		output.text,
		format!("Role `{ROLE_NAME}` created with ID `{}`", ids.role)
	);
	assert_eq!(output.json["id"], ids.role.to_string());
}

/// The API takes a description with every role, so one that isn't given is
/// sent empty.
#[tokio::test]
async fn a_role_without_a_description_has_an_empty_one() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_permissions(server, &ids).await;
	mount_create(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"role",
			"create",
			ROLE_NAME,
			"--permissions",
			&ids.view.to_string(),
		],
	)
	.await
	.expect("creating the role failed");

	let body = setup::sole_body::<CreateNewRoleRequest>(server, "POST", &ids.list_route()).await;

	assert_eq!(body.role.description, "");
	assert_eq!(body.permissions, BTreeSet::from([ids.view]));
}

#[tokio::test]
async fn needs_a_name_and_a_permission() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let result = setup::run_unattended(setup::state(ids.workspace), &["role", "create"]).await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|flag| flag.flag.as_str()).eq(["<NAME>", "--permission"])
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, a role is asked for: its name, its description, and its
/// permissions, which are ticked on a list of every one there is.
#[tokio::test]
async fn asks_for_the_role_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_permissions(server, &ids).await;
	mount_create(server, &ids).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["role", "create"]);
	let shown = terminal
		.sees("Name")
		.answers(ROLE_NAME)
		.sees("Description (empty for none)")
		.answers(DESCRIPTION)
		.sees("Permissions")
		.sees(EDIT)
		.presses(Key::Down)
		.presses(Key::Space)
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		setup::sole_body::<CreateNewRoleRequest>(server, "POST", &ids.list_route()).await,
		CreateNewRoleRequest {
			role: role(ROLE_NAME, false),
			permissions: BTreeSet::from([ids.edit]),
		}
	);
	assert!(
		shown.contains(&format!("Role `{ROLE_NAME}` created")),
		"{shown}"
	);
}
