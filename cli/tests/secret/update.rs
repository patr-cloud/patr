//! `patr secret update`.

use std::io::Write;

use tempfile::NamedTempFile;

use super::*;
use crate::terminal::{Key, Terminal};

/// The name is the only thing sent, so the value stays as it is.
#[tokio::test]
async fn renames_the_secret_and_leaves_its_value() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["secret", "update", SECRET_NAME, "--name", "new-name"],
	)
	.await
	.expect("updating the secret failed");

	let body = setup::sole_body::<UpdateSecretRequest>(server, "PATCH", &ids.route()).await;

	assert_eq!(body.name, "new-name");
	assert_eq!(body.value, None);
	assert_eq!(output.text, "Renamed the secret to `new-name`");
}

/// The API takes the name with every update, so a change of the value alone
/// sends the name the secret has.
#[tokio::test]
async fn changes_the_value_and_keeps_the_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["secret", "update", SECRET_NAME, "--value", "hunter3"],
	)
	.await
	.expect("updating the secret failed");

	let body = setup::sole_body::<UpdateSecretRequest>(server, "PATCH", &ids.route()).await;

	assert_eq!(body.name, SECRET_NAME);
	assert_eq!(body.value.as_deref(), Some("hunter3"));
	assert_eq!(
		output.text,
		format!(
			"Changed the value of secret `{SECRET_NAME}`. The deployments using it will restart."
		)
	);
}

#[tokio::test]
async fn renames_and_changes_the_value_from_a_file() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let mut file = NamedTempFile::new().expect("failed to create a temp file");

	file.write_all(b"from-a-file")
		.expect("failed to write the temp file");
	mount_secret(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"secret",
			"update",
			SECRET_NAME,
			"-n",
			"new-name",
			"--value-file",
			&file.path().display().to_string(),
		],
	)
	.await
	.expect("updating the secret failed");

	let body = setup::sole_body::<UpdateSecretRequest>(server, "PATCH", &ids.route()).await;

	assert_eq!(body.name, "new-name");
	assert_eq!(body.value.as_deref(), Some("from-a-file"));
	assert_eq!(
		output.text,
		"Renamed the secret to `new-name` and changed its value. The deployments using it will \
		 restart."
	);
}

#[tokio::test]
async fn needs_something_to_change() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;

	let error = setup::run_unattended(
		setup::state(ids.workspace),
		&["secret", "update", SECRET_NAME],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		"nothing to update: pass --name, --value or --value-file"
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn refuses_a_value_along_with_a_file() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"secret",
			"update",
			SECRET_NAME,
			"--value",
			"hunter3",
			"--value-file",
			"/nowhere",
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		"--value and --value-file can't be given together"
	);
	setup::assert_no_writes(server).await;
}

/// On a terminal, a secret given with nothing to change is asked for its
/// name, with the one it has to edit, and whether to change its value.
#[tokio::test]
async fn asks_what_to_change_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;
	mount_update(server, &ids).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["secret", "update", SECRET_NAME],
	);
	let shown = terminal
		.sees("Name")
		.presses(Key::Enter)
		.sees("Change its value?")
		.answers("y")
		.sees("Value")
		.answers("hunter3")
		.ends();

	let body = setup::sole_body::<UpdateSecretRequest>(server, "PATCH", &ids.route()).await;

	assert_eq!(body.name, SECRET_NAME);
	assert_eq!(body.value.as_deref(), Some("hunter3"));
	assert!(!shown.contains("hunter3"), "{shown}");
}
