//! `patr secret info`.

use wiremock::matchers::query_param;

use super::*;
use crate::terminal::{Key, Terminal};

#[tokio::test]
async fn prints_the_secret() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_secret(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["secret", "info", SECRET_NAME],
	)
	.await
	.expect("secret info failed");

	for shown in [SECRET_NAME, &ids.secret.to_string()] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert_eq!(output.json["secret"]["name"], SECRET_NAME);
}

/// On a terminal, a resource that isn't given is picked from a list, whose
/// first row asks what to search for. What is typed there is what the API
/// is asked for.
#[tokio::test]
async fn picks_the_secret_from_a_list_that_can_be_searched_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let other = setup::uuid(9);

	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(setup::success_list(
			ListSecretsForWorkspaceResponse {
				secrets: vec![
					WithId::new(other, secret("api-key")),
					WithId::new(ids.secret, secret(SECRET_NAME)),
				],
			},
			2,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.and(query_param("search[name]", "db"))
		.respond_with(setup::success_list(
			ListSecretsForWorkspaceResponse {
				secrets: vec![WithId::new(ids.secret, secret(SECRET_NAME))],
			},
			1,
		))
		.with_priority(1)
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(setup::success(GetSecretInfoResponse {
			secret: WithId::new(ids.secret, secret(SECRET_NAME)),
		}))
		.mount(server)
		.await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["secret", "info"]);
	let shown = terminal
		.sees("The secret to print info about")
		.sees("api-key")
		.presses(Key::Up)
		.presses(Key::Enter)
		.sees("? Search")
		.answers("db")
		.sees(SECRET_NAME)
		.presses(Key::Enter)
		.ends();

	assert!(shown.contains(&ids.secret.to_string()), "{shown}");
	assert_eq!(
		setup::routes(server).await.last(),
		Some(&format!("GET {}", ids.route()))
	);
}
