//! `patr managed-url delete`.

use super::*;

/// A managed URL has no name of its own, so it is given by the URL it serves:
/// the list is narrowed by its path, and the URLs of what comes back are
/// asked for to find the one.
#[tokio::test]
async fn deletes_the_managed_url_given_by_its_url() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;
	Mock::given(method("DELETE"))
		.and(path(ids.route()))
		.respond_with(setup::success(DeleteManagedURLResponse))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["managed-url", "delete", URL, "-y"],
	)
	.await
	.expect("deleting the managed URL failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET {}", ids.list_route()),
			format!("POST {}", ids.names_route()),
			format!("GET {}", ids.route()),
			format!("POST {}", ids.names_route()),
			format!("DELETE {}", ids.route()),
		]
	);
	assert!(
		setup::requests(server).await.iter().any(|request| {
			request.url.path() == ids.list_route() &&
				request
					.url
					.query_pairs()
					.any(|(key, value)| key == "search[path]" && value == "/api")
		}),
		"the list wasn't narrowed by the path of the URL"
	);
	assert_eq!(
		output.text,
		format!("Deleted managed URL `{URL}` successfully")
	);
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&["managed-url", "delete", &ids.managed_url.to_string()],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the managed URL was deleted without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
