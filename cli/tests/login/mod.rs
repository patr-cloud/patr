//! `patr login`.

use cli::prelude::*;

use crate::setup;

/// A runner's token can't log in, and is refused before anything is sent.
#[tokio::test]
async fn login_refuses_a_runner_token() {
	use clap::Parser;

	let server = setup::reset().await;

	let AppArgs { args, command } =
		AppArgs::try_parse_from(["patr", "login", "--token", "patr_rn_runner-token"])
			.expect("failed to parse args");
	let result = cli::commands::execute(command, args, AppState::default()).await;

	assert!(
		matches!(
			&result,
			Err(AppError::ParseError(message)) if message.contains("runner setup reconnect")
		),
		"a `patr_rn_` token wasn't refused: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}

/// Neither can a service account's, which only goes with `--token`.
#[tokio::test]
async fn login_refuses_a_service_account_token() {
	use clap::Parser;

	let server = setup::reset().await;

	let AppArgs { args, command } =
		AppArgs::try_parse_from(["patr", "login", "--token", "patr_sa_service-account-token"])
			.expect("failed to parse args");
	let result = cli::commands::execute(command, args, AppState::default()).await;

	assert!(
		matches!(
			&result,
			Err(AppError::ParseError(message)) if message.contains("--token")
		),
		"a `patr_sa_` token wasn't refused: {result:?}"
	);
	assert!(setup::requests(server).await.is_empty());
}
