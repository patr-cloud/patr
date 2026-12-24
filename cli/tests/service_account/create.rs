//! `patr service-account create`.

use super::*;
use crate::terminal::Terminal;

/// The token is only ever in the response to this call, so it is printed.
#[tokio::test]
async fn creates_the_account_with_no_roles_and_prints_its_token() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("POST"))
		.and(path(ids.list_route()))
		.respond_with(setup::success(CreateServiceAccountResponse {
			id: WithId::from(ids.account),
			token: TOKEN.to_string(),
		}))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"create",
			ACCOUNT_NAME,
			"--description",
			DESCRIPTION,
		],
	)
	.await
	.expect("creating the service account failed");

	assert_eq!(
		setup::sole_body::<CreateServiceAccountRequest>(server, "POST", &ids.list_route()).await,
		CreateServiceAccountRequest {
			service_account: account(),
			role_bindings: vec![],
		}
	);
	for shown in [
		format!(
			"Service account `{ACCOUNT_NAME}` created with ID `{}`",
			ids.account
		),
		format!("Token: {TOKEN}"),
		format!("patr service-account grant {ACCOUNT_NAME} --role <ROLE> --on <RESOURCE>"),
	] {
		assert!(output.text.contains(&shown), "{}", output.text);
	}
	assert_eq!(output.json["token"], TOKEN);
}

#[tokio::test]
async fn needs_a_name() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let result =
		setup::run_unattended(setup::state(ids.workspace), &["service-account", "create"]).await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|flag| flag.flag.as_str()).eq(["<NAME>"])
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn asks_for_the_account_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("POST"))
		.and(path(ids.list_route()))
		.respond_with(setup::success(CreateServiceAccountResponse {
			id: WithId::from(ids.account),
			token: TOKEN.to_string(),
		}))
		.mount(server)
		.await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["service-account", "create"]);
	let shown = terminal
		.sees("Name")
		.answers(ACCOUNT_NAME)
		.sees("Description (empty for none)")
		.answers("")
		.ends();

	assert_eq!(
		setup::sole_body::<CreateServiceAccountRequest>(server, "POST", &ids.list_route()).await,
		CreateServiceAccountRequest {
			service_account: ServiceAccount {
				name: ACCOUNT_NAME.to_string(),
				description: None,
			},
			role_bindings: vec![],
		}
	);
	assert!(shown.contains(&format!("Token: {TOKEN}")), "{shown}");
}
