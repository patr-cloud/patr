use std::sync::LazyLock;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use bollard::{
	Docker,
	errors::Error as DockerError,
	models::{ConfigSpec, HealthConfig, Mount, MountType, NetworkCreateRequest},
	service::{
		EndpointPortConfig,
		EndpointPortConfigProtocolEnum,
		EndpointPortConfigPublishModeEnum,
		EndpointSpec,
		NetworkAttachmentConfig,
		ServiceSpec,
		ServiceSpecMode,
		ServiceSpecModeReplicated,
		ServiceSpecUpdateConfig,
		ServiceSpecUpdateConfigOrderEnum,
		TaskSpec,
		TaskSpecContainerSpec,
		TaskSpecContainerSpecConfigs,
		TaskSpecContainerSpecFile1,
	},
};
use common::runner::controller::spec_hash;
use models::utils::constants::MANAGED_URL_PATH_REGEX;
use regex::Regex;

use crate::prelude::*;

/// Brings the ingress up to date, serving exactly `routes`: the network, the
/// Caddyfile and error pages, the ingress service and, on a private runner,
/// the tunnel. Returns the names of the configs they use.
pub(crate) async fn reconcile(
	DockerRunner {
		docker, settings, ..
	}: &DockerRunner,
	routes: &[Route],
	hash: &str,
) -> Result<Vec<String>, RunnerError> {
	let labels = crate::utils::object_labels(Key::System);

	match docker
		.inspect_network(constants::INGRESS_NETWORK_NAME, None)
		.await
	{
		Ok(_) => {}
		Err(DockerError::DockerResponseServerError {
			status_code: 404, ..
		}) => {
			docker
				.create_network(NetworkCreateRequest {
					name: String::from(constants::INGRESS_NETWORK_NAME),
					driver: Some(String::from("overlay")),
					ingress: Some(false),
					config_only: Some(false),
					enable_ipv4: Some(true),
					enable_ipv6: Some(settings.data.enable_ipv6),
					labels: Some(labels.clone()),
					..Default::default()
				})
				.await
				.map_err(RunnerError::host)?;
		}
		Err(err) => return Err(RunnerError::host(err)),
	}

	// The whole Caddyfile: the base, then one site per route. A route that
	// isn't safe to write is left out, and the rest still apply.
	let mut caddyfile = String::from(include_str!("../../../assets/runner/Caddyfile.base"));
	for route in routes {
		match generate_config_for_route(route, settings.data.runner_exposure_type.is_private()) {
			Ok(config) => caddyfile.push_str(&config),
			Err(err) => warn!(?route, %err, "Leaving out a route that isn't safe to serve"),
		}
	}
	let (ingress_config_id, ingress_config_name) = crate::utils::ensure_config(
		docker,
		constants::INGRESS_CONFIG_NAME,
		labels.clone(),
		caddyfile,
	)
	.await?;

	// Where each config is mounted in the ingress, with its ID and name
	let mut ingress_configs = vec![(
		"/etc/caddy/Caddyfile",
		ingress_config_id,
		ingress_config_name,
	)];

	// The pages Caddy serves for its own errors: 503 for a route to a
	// deployment that shouldn't run, 502 when it can't reach one.
	for (path, base_name, page) in [
		(
			"/etc/caddy/pages/503.html",
			"patr-error-page-503",
			include_str!("../../../assets/error-pages/deployment-stopped.html"),
		),
		(
			"/etc/caddy/pages/502.html",
			"patr-error-page-502",
			include_str!("../../../assets/error-pages/connection-error.html"),
		),
	] {
		let page = generate_error_page(page, &settings.instance, settings.runner_id);
		let (config_id, config_name) =
			crate::utils::ensure_config(docker, base_name, labels.clone(), page).await?;
		ingress_configs.push((path, config_id, config_name));
	}

	let ingress_config_names = ingress_configs
		.iter()
		.map(|(_, _, name)| name.clone())
		.collect::<Vec<_>>();

	// Always deploy Caddy as the ingress service, regardless of exposure type
	crate::utils::ensure_service(
		docker,
		build_ingress_spec(settings, ingress_configs),
		&spec_hash(&(hash, constants::INGRESS_IMAGE))?,
	)
	.await?;

	// For private runners, also deploy the Cloudflare tunnel as a separate
	// service. It can't run until the WebSocket loop has stored its token.
	if settings.data.runner_exposure_type.is_private() &&
		let Some(token) = tunnel_token(docker).await?
	{
		// The token is passed in, not mounted, so it has to be in the hash.
		let hash = spec_hash(&(hash, constants::TUNNEL_IMAGE, &token))?;
		crate::utils::ensure_service(docker, get_cloudflare_spec(token), &hash).await?;
	}

	// The tunnel token isn't mounted, but the tunnel is built from its config
	Ok(ingress_config_names
		.into_iter()
		.chain([String::from(constants::TUNNEL_TOKEN_CONFIG_NAME)])
		.collect())
}

/// A host that's safe to write into a Caddyfile site address: lowercase DNS
/// labels separated by dots.
static HOST: LazyLock<Regex> = LazyLock::new(|| {
	Regex::new(r"^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*$")
		.expect("the host regex is valid")
});

/// A path that's safe to write into a Caddyfile site address, the same rule
/// the API enforces when the URL is created.
static PATH: LazyLock<Regex> =
	LazyLock::new(|| Regex::new(MANAGED_URL_PATH_REGEX).expect("the path regex is valid"));

/// Generate the Caddyfile config for a route. This will read the Caddyfile
/// template from the assets folder and replace the placeholders with the actual
/// values. A route to a deployment that shouldn't run answers 503.
///
/// `is_private` corresponds to runners fronted by a Cloudflare Tunnel — TLS
/// terminates at Cloudflare and `cloudflared` forwards to Caddy as HTTP. The
/// site address gets an explicit `http://` prefix so Caddy doesn't auto-enable
/// HTTPS and generate an HTTP→HTTPS redirect that would loop back through
/// `cloudflared`. Public runners terminate TLS at Caddy itself, so we leave
/// the scheme blank and let auto-HTTPS do its thing.
pub fn generate_config_for_route(route: &Route, is_private: bool) -> Result<String, RunnerError> {
	let address = match &route.host {
		RouteHost::Default => format!("{}-{}.onpatr.cloud", route.port, route.deployment_id),
		RouteHost::Managed(host) => {
			if !HOST.is_match(host) || !PATH.is_match(&route.path) {
				return Err(RunnerError::host(format!(
					"host `{host}` or path `{}` can't be routed safely",
					route.path
				)));
			}
			// The `*` makes Caddy's site-address path matcher a
			// substring-prefix instead of the default exact match — so a
			// managed URL at `/api` routes `/api`, `/api/foo`, `/api/v1/users`,
			// etc. Root-path managed URLs land on `host/*` which matches
			// everything.
			format!("{host}{}*", route.path)
		}
	};
	Ok(format!(
		include_str!("../../../assets/runner/Caddyfile.route.template"),
		scheme = if is_private { "http://" } else { "" },
		address = address,
		handler = if route.should_run {
			format!(
				"reverse_proxy {}.onpatr.local:{}",
				route.deployment_id, route.port
			)
		} else {
			String::from("error 503")
		},
	))
}

/// Generate the page the ingress serves for one of its own errors from the
/// one in the assets folder. The pages are shared with the Cloudflare worker
/// and Cloudflare's own error pages. Cloudflare fills the `cloudflare` block,
/// so the runner drops it, and marks the page as its own in the `origin`
/// slot. They link to Patr Cloud's assets and dashboard, which a self-hosted
/// instance's take the place of.
pub fn generate_error_page(page: &str, instance: &Instance, runner_id: Uuid) -> String {
	let mut page = String::from(page);
	if let Some(start) = page.find("<!-- cloudflare -->") &&
		let Some(end) = page.find("<!-- /cloudflare -->")
	{
		page.replace_range(start..end + "<!-- /cloudflare -->".len(), "");
	}
	let page = page.replace(
		"<!-- origin -->",
		&format!(
			r#"<p style="margin: 14px 0 0; font-size: 9px; color: #4a4260;">via runner {}</p>"#,
			runner_id
		),
	);
	match instance {
		Instance::Cloud => page,
		Instance::SelfHosted(_) => page
			.replace("https://assets.patr.cloud", &instance.assets())
			.replace("https://app.patr.cloud", &instance.dashboard()),
	}
}

/// Read the cloudflare tunnel token from its config, if it has one.
pub(crate) async fn tunnel_token(docker: &Docker) -> Result<Option<String>, RunnerError> {
	// `inspect_config` returns Data base64-encoded (Docker re-encodes the
	// stored bytes for transport). We decode it back to the raw token.
	let data = match docker
		.inspect_config(constants::TUNNEL_TOKEN_CONFIG_NAME)
		.await
	{
		Ok(config) => config.spec.and_then(|spec| spec.data),
		Err(DockerError::DockerResponseServerError {
			status_code: 404, ..
		}) => None,
		Err(err) => return Err(RunnerError::host(err)),
	};
	data.map(|data| {
		String::from_utf8(BASE64.decode(data).map_err(RunnerError::host)?)
			.map_err(RunnerError::host)
	})
	.transpose()
}

/// Update the cloudflare tunnel token, if it has changed, and return whether
/// it did. This is done by deleting the config, if it exists, and creating a
/// new one with the updated token.
pub async fn update_ingress_tunnel_token(
	docker: &Docker,
	new_token: String,
) -> Result<bool, RunnerError> {
	if tunnel_token(docker).await?.as_deref() == Some(new_token.as_str()) {
		return Ok(false);
	}

	// Tunnel token config is NOT mounted in any service (cloudflare spec reads
	// it via inspect_config and passes as env var), so we can delete + recreate.
	match docker
		.delete_config(constants::TUNNEL_TOKEN_CONFIG_NAME)
		.await
	{
		Ok(()) |
		Err(DockerError::DockerResponseServerError {
			status_code: 404, ..
		}) => {}
		Err(err) => return Err(RunnerError::host(err)),
	}

	docker
		.create_config(ConfigSpec {
			name: Some(String::from(constants::TUNNEL_TOKEN_CONFIG_NAME)),
			labels: Some(crate::utils::object_labels(Key::System)),
			data: Some(BASE64.encode(new_token.as_bytes())),
			templating: None,
		})
		.await
		.map_err(RunnerError::host)?;

	Ok(true)
}

/// Build the service spec for the ingress service, with the given configs
/// mounted in the service.
fn build_ingress_spec(
	settings: &RunnerSettings<DockerSettings>,
	configs: Vec<(&str, String, String)>,
) -> ServiceSpec {
	let networks = Some(vec![NetworkAttachmentConfig {
		target: Some(String::from(constants::INGRESS_NETWORK_NAME)),
		aliases: Some(vec![String::from("patr-ingress"), String::from("ingress")]),
		driver_opts: None,
	}]);

	ServiceSpec {
		name: Some(String::from(constants::INGRESS_SERVICE_NAME)),
		// Set by `ensure_service`, which adds the spec hash to them
		labels: None,
		task_template: Some(TaskSpec {
			plugin_spec: None,
			container_spec: Some(TaskSpecContainerSpec {
				image: Some(String::from(constants::INGRESS_IMAGE)),
				labels: Some(crate::utils::object_labels(Key::System)),
				env: Some(vec![format!(
					"ACME_CA_URL={}",
					if cfg!(debug_assertions) {
						"https://acme-staging-v02.api.letsencrypt.org/directory"
					} else {
						"https://acme-v02.api.letsencrypt.org/directory"
					}
				)]),
				configs: Some(
					configs
						.into_iter()
						.map(
							|(path, config_id, config_name)| TaskSpecContainerSpecConfigs {
								file: Some(TaskSpecContainerSpecFile1 {
									name: Some(String::from(path)),
									mode: Some(0o444),
									uid: Some("0".to_string()),
									gid: Some("0".to_string()),
								}),
								config_id: Some(config_id),
								config_name: Some(config_name),
								runtime: None,
							},
						)
						.collect(),
				),
				// The new task only takes traffic, and the old one only stops,
				// once Caddy has loaded the whole Caddyfile: the metrics
				// listener is part of it.
				healthcheck: Some(HealthConfig {
					test: Some(vec![
						String::from("CMD"),
						String::from("wget"),
						String::from("-q"),
						String::from("--spider"),
						String::from("http://localhost:9180/metrics"),
					]),
					interval: Some(5_000_000_000), // 5s in nanoseconds
					timeout: Some(3_000_000_000),  // 3s in nanoseconds
					retries: Some(3),
					start_period: Some(5_000_000_000), // 5s in nanoseconds
					..Default::default()
				}),
				// Mount a named volume to store the TLS certs, so they persist across service
				// updates and restarts
				mounts: Some(vec![Mount {
					target: Some(String::from("/data")),
					source: Some(String::from(constants::INGRESS_TLS_CERTS_VOLUME_NAME)),
					typ: Some(MountType::VOLUME),
					read_only: Some(false),
					..Default::default()
				}]),
				..Default::default()
			}),
			networks,
			..Default::default()
		}),
		mode: Some(ServiceSpecMode {
			replicated: Some(ServiceSpecModeReplicated { replicas: Some(1) }),
			..Default::default()
		}),
		// Start the new task before stopping the old one, so a route change
		// doesn't drop traffic
		update_config: Some(ServiceSpecUpdateConfig {
			order: Some(ServiceSpecUpdateConfigOrderEnum::START_FIRST),
			..Default::default()
		}),
		// Only publish ports for public runners — private runners receive
		// traffic through the Cloudflare tunnel, not directly
		endpoint_spec: if settings.data.runner_exposure_type.is_private() {
			None
		} else {
			Some(EndpointSpec {
				mode: None,
				ports: Some(vec![
					EndpointPortConfig {
						name: None,
						protocol: Some(EndpointPortConfigProtocolEnum::TCP),
						target_port: Some(80),
						published_port: Some(settings.data.ingress_http_listen_port.into()),
						publish_mode: Some(EndpointPortConfigPublishModeEnum::INGRESS),
					},
					EndpointPortConfig {
						name: None,
						protocol: Some(EndpointPortConfigProtocolEnum::TCP),
						target_port: Some(443),
						published_port: Some(settings.data.ingress_https_listen_port.into()),
						publish_mode: Some(EndpointPortConfigPublishModeEnum::INGRESS),
					},
				]),
			})
		},
		..Default::default()
	}
}

/// Get the service spec for the cloudflare tunnel service, with the given
/// ingress token
fn get_cloudflare_spec(tunnel_token: String) -> ServiceSpec {
	let networks = Some(vec![NetworkAttachmentConfig {
		target: Some(String::from(constants::INGRESS_NETWORK_NAME)),
		..Default::default()
	}]);

	ServiceSpec {
		name: Some(String::from(constants::TUNNEL_SERVICE_NAME)),
		// Set by `ensure_service`, which adds the spec hash to them
		labels: None,
		task_template: Some(TaskSpec {
			plugin_spec: None,
			container_spec: Some(TaskSpecContainerSpec {
				image: Some(String::from(constants::TUNNEL_IMAGE)),
				labels: Some(crate::utils::object_labels(Key::System)),
				command: Some(vec![
					String::from("cloudflared"),
					String::from("tunnel"),
					String::from("run"),
				]),
				env: Some(vec![format!("TUNNEL_TOKEN={}", tunnel_token)]),
				..Default::default()
			}),
			networks,
			..Default::default()
		}),
		mode: Some(ServiceSpecMode {
			replicated: Some(ServiceSpecModeReplicated { replicas: Some(1) }),
			..Default::default()
		}),
		..Default::default()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The page for a route to a deployment that shouldn't run.
	const DEPLOYMENT_STOPPED: &str =
		include_str!("../../../assets/error-pages/deployment-stopped.html");
	/// The page for a deployment that can't be reached.
	const CONNECTION_ERROR: &str =
		include_str!("../../../assets/error-pages/connection-error.html");

	/// On Patr Cloud the pages keep their links to its assets and dashboard.
	#[test]
	fn the_pages_of_a_cloud_runner_keep_their_links() {
		for page in [DEPLOYMENT_STOPPED, CONNECTION_ERROR] {
			let page = generate_error_page(page, &Instance::Cloud, Uuid::nil());
			assert!(
				page.contains("https://assets.patr.cloud/error-pages/index.css"),
				"{page}"
			);
			assert!(page.contains(r#"href="https://app.patr.cloud""#), "{page}");
		}
	}

	/// The pages of a self-hosted instance's runner load their assets from the
	/// instance and link to its dashboard, and nothing in them names Patr
	/// Cloud. Apart from those addresses they are the pages of a cloud runner.
	#[test]
	fn the_pages_of_a_self_hosted_runner_name_its_instance() {
		for (address, assets, dashboard) in [
			(
				"https://patr.example.com",
				"https://patr.example.com/assets",
				"https://patr.example.com",
			),
			(
				"http://localhost:4000",
				"http://localhost:4000/assets",
				"http://localhost:4000",
			),
		] {
			let instance = address.parse::<Instance>().unwrap();
			for page in [DEPLOYMENT_STOPPED, CONNECTION_ERROR] {
				let cloud = generate_error_page(page, &Instance::Cloud, Uuid::nil());
				let self_hosted = generate_error_page(page, &instance, Uuid::nil());

				for link in [
					format!(r#"<link rel="stylesheet" href="{assets}/error-pages/index.css">"#),
					format!(
						r#"<img src="{assets}/error-pages/patr-lowercase.png" alt="Patr" class="logo">"#
					),
					format!(r#"<script src="{assets}/error-pages/index.js"></script>"#),
					format!(r#"<a href="{dashboard}">Go to Dashboard</a>"#),
				] {
					assert!(
						self_hosted.contains(&link),
						"{link} is not in {self_hosted}"
					);
				}
				assert!(!self_hosted.contains("patr.cloud"), "{self_hosted}");
				assert_eq!(
					self_hosted
						.replace(&format!("{assets}/"), "https://assets.patr.cloud/")
						.replace(
							&format!(r#"href="{dashboard}""#),
							r#"href="https://app.patr.cloud""#
						),
					cloud
				);
			}
		}
	}
}
