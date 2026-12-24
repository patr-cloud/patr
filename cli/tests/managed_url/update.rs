//! `patr managed-url update`.

use super::*;

/// Mount `POST /workspace/{id}/managed-url/{managed_url_id}`.
async fn mount_update(server: &MockServer, ids: &Ids) {
	Mock::given(method("POST"))
		.and(path(ids.route()))
		.respond_with(setup::success(UpdateManagedURLResponse))
		.mount(server)
		.await;
}

/// The API replaces the whole of it, so what isn't given is sent back as it
/// is.
#[tokio::test]
async fn changes_the_path_and_keeps_what_it_does() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["managed-url", "update", URL, "--path", "/v2"],
	)
	.await
	.expect("updating the managed URL failed");

	assert_eq!(
		setup::sole_body::<UpdateManagedURLRequest>(server, "POST", &ids.route()).await,
		UpdateManagedURLRequest {
			path: "/v2".to_string(),
			url_type: ids.proxy_deployment(),
		}
	);
	assert_eq!(output.text, format!("Updated managed URL `{URL}`"));
}

#[tokio::test]
async fn replaces_what_it_does_and_keeps_the_path() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;
	mount_update(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"managed-url",
			"update",
			&ids.managed_url.to_string(),
			"--type",
			"redirect",
			"--url",
			"https://example.org",
			"--permanent-redirect",
		],
	)
	.await
	.expect("updating the managed URL failed");

	assert_eq!(
		setup::sole_body::<UpdateManagedURLRequest>(server, "POST", &ids.route()).await,
		UpdateManagedURLRequest {
			path: "/api".to_string(),
			url_type: ManagedUrlType::Redirect {
				url: "https://example.org".to_string(),
				permanent_redirect: true,
				http_only: false,
			},
		}
	);
}

#[tokio::test]
async fn needs_something_to_change() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;

	let error = setup::run_unattended(setup::state(ids.workspace), &["managed-url", "update", URL])
		.await
		.unwrap_err();

	assert_eq!(
		error.to_string(),
		"nothing to update: pass --path or --type"
	);
	setup::assert_no_writes(server).await;
}

/// A type is replaced as a whole, so what it takes has to be given with it.
#[tokio::test]
async fn a_type_needs_what_it_takes() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_managed_url(server, &ids, ids.proxy_deployment()).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&[
			"managed-url",
			"update",
			&ids.managed_url.to_string(),
			"--type",
			"redirect",
		],
	)
	.await;

	assert!(
		matches!(
			&result,
			Err(AppError::MissingInput { flags })
				if flags.iter().map(|flag| flag.flag.as_str()).eq(["--url"])
		),
		"{result:?}"
	);
	setup::assert_no_writes(server).await;
}
