//! `patr secret create`.

use std::io::Write;

use tempfile::NamedTempFile;

use super::*;

/// Mount `POST /workspace/{id}/secret`.
async fn mount_create(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(ids.list_route()))
		.respond_with(setup::success(CreateSecretResponse {
			id: WithId::from(ids.secret),
		}))
		.mount(server)
		.await;
}

#[tokio::test]
async fn creates_the_secret_with_the_value_given() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["secret", "create", SECRET_NAME, "--value", "hunter2"],
	)
	.await
	.expect("creating the secret failed");

	let body = setup::sole_body::<CreateSecretRequest>(server, "POST", &ids.list_route()).await;

	assert_eq!(body.name, SECRET_NAME);
	assert_eq!(body.value, "hunter2");
	assert_eq!(
		output.text,
		format!("Secret `{SECRET_NAME}` created with ID `{}`", ids.secret)
	);
	assert!(!output.text.contains("hunter2"));
	assert_eq!(output.json["id"], ids.secret.to_string());
}

#[tokio::test]
async fn reads_the_value_from_a_file() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let mut file = NamedTempFile::new().expect("failed to create a temp file");

	file.write_all(b"from-a-file")
		.expect("failed to write the temp file");
	mount_create(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"secret",
			"create",
			SECRET_NAME,
			"--value-file",
			&file.path().display().to_string(),
		],
	)
	.await
	.expect("creating the secret failed");

	assert_eq!(
		setup::sole_body::<CreateSecretRequest>(server, "POST", &ids.list_route())
			.await
			.value,
		"from-a-file"
	);
}

#[tokio::test]
async fn refuses_a_value_along_with_a_file() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"secret",
			"create",
			SECRET_NAME,
			"--value",
			"hunter2",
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

#[tokio::test]
async fn needs_a_name_and_a_value() {
	let ids = Ids::new();
	let server = setup::reset().await;

	for (argv, missing) in [
		(vec!["secret", "create", "--value", "hunter2"], "<NAME>"),
		(vec!["secret", "create", SECRET_NAME], "--value"),
	] {
		let result = setup::run_unattended(setup::state(ids.workspace), &argv).await;

		assert!(
			matches!(
				&result,
				Err(AppError::MissingInput { flags })
					if flags.iter().map(|flag| flag.flag.as_str()).eq([missing])
			),
			"`{missing}` wasn't asked for: {result:?}"
		);
	}
	setup::assert_no_writes(server).await;
}
