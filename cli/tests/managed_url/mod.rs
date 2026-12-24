//! Tests for the `patr managed-url` commands.

pub mod create;
pub mod delete;
pub mod info;
pub mod list;
pub mod update;
pub mod verify;

use cli::prelude::*;
use models::api::workspace::{ResourceInfo, managed_url::*};
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::setup;

/// The URL that the managed URL the tests work on serves, which is what it is
/// named by.
const URL: &str = "app.example.com/api";
/// The domain of [`URL`].
const DOMAIN_NAME: &str = "example.com";
/// The deployment that [`URL`] sends requests to.
const DEPLOYMENT_NAME: &str = "web";

/// The IDs the managed URL tests use.
struct Ids {
	workspace: Uuid,
	managed_url: Uuid,
	domain: Uuid,
	deployment: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: setup::uuid(1),
			managed_url: setup::uuid(2),
			domain: setup::uuid(3),
			deployment: setup::uuid(4),
		}
	}

	/// The path of the workspace's managed URLs in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/managed-url", self.workspace)
	}

	/// The path of the managed URL in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.managed_url)
	}

	/// The path the names of resources are asked for at
	fn names_route(&self) -> String {
		format!("/workspace/{}/resources-info", self.workspace)
	}

	/// What [`URL`] does unless a test says otherwise: it sends requests to
	/// port 8080 of [`DEPLOYMENT_NAME`]
	fn proxy_deployment(&self) -> ManagedUrlType {
		ManagedUrlType::ProxyDeployment {
			deployment_id: self.deployment,
			port: 8080,
		}
	}

	/// The managed URL at [`URL`], doing `url_type`
	fn managed_url(&self, url_type: ManagedUrlType) -> ManagedUrl {
		ManagedUrl {
			sub_domain: "app".to_string(),
			domain_id: self.domain,
			path: "/api".to_string(),
			url_type,
			is_active: true,
		}
	}
}

/// Mount the names of the managed URL and of the deployment it sends requests
/// to.
async fn mount_names(server: &MockServer, ids: &Ids) {
	let (managed_url, deployment) = (ids.managed_url, ids.deployment);

	setup::mount_resources_info(server, ids.workspace, move |id| {
		if id == managed_url {
			Some(ResourceInfo {
				name: URL.to_string(),
				resource_type: ResourceType::ManagedURL,
			})
		} else if id == deployment {
			Some(ResourceInfo {
				name: DEPLOYMENT_NAME.to_string(),
				resource_type: ResourceType::Deployment,
			})
		} else {
			None
		}
	})
	.await;
}

/// Mount the managed URL at [`URL`], doing `url_type`: the list it is looked
/// up in by its URL, the managed URL itself, and the names of it and of its
/// deployment.
async fn mount_managed_url(server: &MockServer, ids: &Ids, url_type: ManagedUrlType) {
	let managed_url = WithId::new(ids.managed_url, ids.managed_url(url_type));

	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(setup::success_list(
			ListManagedURLResponse {
				urls: vec![managed_url.clone()],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(setup::success(GetManagedURLInfoResponse { managed_url }))
		.mount(server)
		.await;
	mount_names(server, ids).await;
}
