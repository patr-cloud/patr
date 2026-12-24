//! `patr managed-url create`.

use models::api::workspace::domain::*;

use super::*;
use crate::{
	apply::{
		external_deployment,
		mount_deployment_info,
		mount_deployment_list,
		running_details_with_volume,
	},
	terminal::{Key, Terminal},
};

/// Mount what `create` looks up and calls: the domain and the deployment it
/// is given by name, the call that creates the managed URL, and its name.
async fn mount_create(server: &MockServer, ids: &Ids) {
	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}/domain", ids.workspace)))
		.respond_with(setup::success_list(
			ListDomainsInWorkspaceResponse {
				domains: vec![WithId::new(
					ids.domain,
					WorkspaceDomain {
						name: DOMAIN_NAME.to_string(),
						last_verified: None,
						is_verified: true,
					},
				)],
			},
			1,
		))
		.mount(server)
		.await;
	mount_deployment_list(
		server,
		ids.workspace,
		vec![WithId::new(
			ids.deployment,
			external_deployment(DEPLOYMENT_NAME, setup::uuid(5), setup::uuid(6), "1.27"),
		)],
	)
	.await;
	Mock::given(method("POST"))
		.and(path(ids.list_route()))
		.respond_with(setup::success(CreateManagedURLResponse {
			id: WithId::from(ids.managed_url),
		}))
		.mount(server)
		.await;
	mount_names(server, ids).await;
}

#[tokio::test]
async fn creates_a_url_that_sends_requests_to_a_deployment() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"managed-url",
			"create",
			"--sub-domain",
			"app",
			"--domain",
			DOMAIN_NAME,
			"--path",
			"api",
			"--type",
			"proxy-deployment",
			"--deployment",
			DEPLOYMENT_NAME,
			"--port",
			"8080",
		],
	)
	.await
	.expect("creating the managed URL failed");

	assert_eq!(
		setup::sole_body::<CreateManagedURLRequest>(server, "POST", &ids.list_route()).await,
		CreateManagedURLRequest {
			sub_domain: "app".to_string(),
			domain_id: ids.domain,
			path: "/api".to_string(),
			url_type: ids.proxy_deployment(),
		}
	);
	assert_eq!(
		output.text,
		format!("Managed URL `{URL}` created with ID `{}`", ids.managed_url)
	);
	assert_eq!(output.json["id"], ids.managed_url.to_string());
}

/// The path is `/` unless one is given, and a switch that isn't given is off.
#[tokio::test]
async fn creates_a_url_that_sends_requests_to_another_url() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"managed-url",
			"create",
			"--sub-domain",
			"@",
			"--domain",
			&ids.domain.to_string(),
			"--type",
			"proxy-url",
			"--url",
			"https://example.org",
		],
	)
	.await
	.expect("creating the managed URL failed");

	assert_eq!(
		setup::sole_body::<CreateManagedURLRequest>(server, "POST", &ids.list_route()).await,
		CreateManagedURLRequest {
			sub_domain: "@".to_string(),
			domain_id: ids.domain,
			path: "/".to_string(),
			url_type: ManagedUrlType::ProxyUrl {
				url: "https://example.org".to_string(),
				http_only: false,
			},
		}
	);
}

#[tokio::test]
async fn creates_a_redirect_with_its_switches() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;

	setup::run(
		setup::state(ids.workspace),
		&[
			"managed-url",
			"create",
			"--sub-domain",
			"app",
			"--domain",
			&ids.domain.to_string(),
			"--type",
			"redirect",
			"--url",
			"http://example.org",
			"--permanent-redirect",
			"--http-only",
		],
	)
	.await
	.expect("creating the managed URL failed");

	assert_eq!(
		setup::sole_body::<CreateManagedURLRequest>(server, "POST", &ids.list_route())
			.await
			.url_type,
		ManagedUrlType::Redirect {
			url: "http://example.org".to_string(),
			permanent_redirect: true,
			http_only: true,
		}
	);
}

#[tokio::test]
async fn refuses_a_flag_of_another_type() {
	let ids = Ids::new();
	let server = setup::reset().await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"managed-url",
			"create",
			"--sub-domain",
			"app",
			"--domain",
			&ids.domain.to_string(),
			"--type",
			"redirect",
			"--url",
			"https://example.org",
			"--port",
			"8080",
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		"`--port` can't be given with `--type redirect`"
	);
	assert!(setup::routes(server).await.is_empty());
}

/// What a type takes is only missing once the type is given, and the type is
/// never worked out from the flags of one.
#[tokio::test]
async fn names_what_is_missing() {
	let ids = Ids::new();
	let server = setup::reset().await;

	for (argv, missing) in [
		(
			vec!["managed-url", "create", "--type", "proxy-deployment"],
			vec!["--sub-domain", "--domain", "--deployment", "--port"],
		),
		(
			vec!["managed-url", "create", "--url", "https://example.org"],
			vec!["--sub-domain", "--domain", "--type"],
		),
	] {
		let result = setup::run_unattended(setup::state(ids.workspace), &argv).await;

		assert!(
			matches!(
				&result,
				Err(AppError::MissingInput { flags })
					if flags.iter().map(|flag| flag.flag.as_str()).eq(missing.iter().copied())
			),
			"expected {missing:?} to be missing: {result:?}"
		);
	}
	assert!(setup::routes(server).await.is_empty());
}

/// Mount the domain `create` reads once it is picked, `verified` or not, and
/// the deployment, whose ports are the ones on offer.
async fn mount_picked(server: &MockServer, ids: &Ids, verified: bool) {
	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/domain/{}",
			ids.workspace, ids.domain
		)))
		.respond_with(setup::success(GetDomainInfoInWorkspaceResponse {
			workspace_domain: WithId::new(
				ids.domain,
				WorkspaceDomain {
					name: DOMAIN_NAME.to_string(),
					last_verified: None,
					is_verified: verified,
				},
			),
		}))
		.mount(server)
		.await;
	mount_deployment_info(
		server,
		ids.workspace,
		WithId::new(
			ids.deployment,
			external_deployment(DEPLOYMENT_NAME, setup::uuid(5), setup::uuid(6), "1.27"),
		),
		running_details_with_volume(),
	)
	.await;
}

/// On a terminal, the URL is asked for part by part, and then what it does:
/// the deployment is picked, and its port from the ones it exposes.
#[tokio::test]
async fn asks_for_the_url_and_what_it_does_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;
	mount_picked(server, &ids, true).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["managed-url", "create"]);
	let shown = terminal
		.sees("? Sub-domain")
		.answers("app")
		.sees("? Domain")
		.presses(Key::Enter)
		.sees("? Path")
		.answers("api")
		.sees("What should it do?")
		.presses(Key::Enter)
		.sees("? Deployment")
		.presses(Key::Enter)
		.sees("? Port")
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		setup::sole_body::<CreateManagedURLRequest>(server, "POST", &ids.list_route()).await,
		CreateManagedURLRequest {
			sub_domain: "app".to_string(),
			domain_id: ids.domain,
			path: "/api".to_string(),
			url_type: ids.proxy_deployment(),
		}
	);
	assert!(
		shown.contains(&format!("Managed URL `{URL}` created")),
		"{shown}"
	);
}

/// A domain that isn't verified can't serve a URL, so the command ends as
/// soon as one is picked, and not after the questions that follow.
#[tokio::test]
async fn ends_at_a_domain_that_is_not_verified_on_a_terminal() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_create(server, &ids).await;
	mount_picked(server, &ids, false).await;

	let mut terminal = Terminal::run(setup::state(ids.workspace), &["managed-url", "create"]);
	let shown = terminal
		.sees("? Sub-domain")
		.answers("app")
		.sees("? Domain")
		.presses(Key::Enter)
		.ends();

	assert!(
		shown.contains(&format!("the domain `{DOMAIN_NAME}` isn't verified yet")),
		"{shown}"
	);
	assert!(!shown.contains("? Path"), "{shown}");
	setup::assert_no_writes(server).await;
}
