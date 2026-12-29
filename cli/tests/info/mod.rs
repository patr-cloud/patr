//! `patr info`, and through it what every command that calls the API does
//! with `--token` and the saved login.

pub mod server;

use cli::prelude::*;
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::{
	login::{EMAIL, user_info},
	setup,
};

/// Mount `GET /user`.
async fn mount_user(server: &MockServer) {
	Mock::given(method("GET"))
		.and(path("/user"))
		.respond_with(setup::success(user_info()))
		.mount(server)
		.await;
}

/// The token the one request `info` made was sent with.
async fn token_sent(server: &MockServer) -> String {
	let requests = setup::requests(server).await;

	assert_eq!(requests.len(), 1, "expected one request, got {requests:?}");

	requests[0]
		.headers
		.get("authorization")
		.and_then(|token| token.to_str().ok())
		.expect("the request has no token")
		.to_string()
}

#[tokio::test]
async fn prints_the_user_of_the_saved_login() {
	let server = setup::reset().await;
	mount_user(server).await;

	let output = setup::run(setup::state(Uuid::nil()), &["info"])
		.await
		.expect("info failed");

	assert_eq!(token_sent(server).await, "Bearer patrv1.test-token");
	for shown in [EMAIL, "Ada", "Lovelace"] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["email"], EMAIL);
}

/// A request that takes no query is sent without a `?`.
#[tokio::test]
async fn sends_no_query_when_there_is_none() {
	let server = setup::reset().await;
	mount_user(server).await;

	setup::run(setup::state(Uuid::nil()), &["info"])
		.await
		.expect("info failed");

	assert_eq!(setup::requests(server).await[0].url.query(), None);
}

#[tokio::test]
async fn a_token_given_wins_over_the_saved_login() {
	let server = setup::reset().await;
	mount_user(server).await;

	setup::run(
		setup::state(Uuid::nil()),
		&["info", "--token", "patrv1.given-token"],
	)
	.await
	.expect("info failed");

	assert_eq!(token_sent(server).await, "Bearer patrv1.given-token");
}

#[tokio::test]
async fn a_token_given_needs_no_login() {
	let server = setup::reset().await;
	mount_user(server).await;

	setup::run(
		AppState::default(),
		&["info", "--token", "patrv1.given-token"],
	)
	.await
	.expect("info failed");

	assert_eq!(token_sent(server).await, "Bearer patrv1.given-token");
}

#[tokio::test]
async fn needs_a_login_without_a_token() {
	let server = setup::reset().await;

	let error = setup::run(AppState::default(), &["info"])
		.await
		.unwrap_err();

	assert!(
		matches!(
			&error,
			AppError::NotLoggedIn { server, others } if server.is_cloud() && others.is_empty()
		),
		"{error:?}"
	);
	assert_eq!(
		error.to_string(),
		format!("Not logged in to {}. Run `patr login`.", Instance::Cloud)
	);
	assert!(setup::requests(server).await.is_empty());
}

#[tokio::test]
async fn refuses_an_empty_token() {
	let server = setup::reset().await;

	let error = setup::run(setup::state(Uuid::nil()), &["info", "--token", ""])
		.await
		.unwrap_err();

	assert_eq!(error.to_string(), "--token: the token is empty");
	assert!(setup::requests(server).await.is_empty());
}
