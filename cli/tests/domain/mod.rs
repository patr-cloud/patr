//! Tests for the `patr domain` commands.

pub mod add;
pub mod delete;
pub mod info;
pub mod list;
pub mod verify;

use cli::prelude::*;
use models::api::workspace::domain::*;
use time::OffsetDateTime;
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::setup;

/// The domain the tests work on.
const DOMAIN_NAME: &str = "example.com";

/// The IDs the domain tests use.
struct Ids {
	workspace: Uuid,
	domain: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: setup::uuid(1),
			domain: setup::uuid(2),
		}
	}

	/// The path of the workspace's domains in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/domain", self.workspace)
	}

	/// The path of the domain in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.domain)
	}

	/// What a domain that isn't verified is told to do, which names the
	/// record to add by the domain's ID
	fn steps(&self) -> [String; 3] {
		[
			format!("Name:  _patr-verify.{DOMAIN_NAME}"),
			format!("Value: {}", self.domain),
			format!("Then run `patr domain verify {DOMAIN_NAME}`."),
		]
	}
}

/// A domain with the given name, `verified` or not.
fn domain(name: &str, verified: bool) -> WorkspaceDomain {
	WorkspaceDomain {
		name: name.to_string(),
		last_verified: verified.then_some(OffsetDateTime::UNIX_EPOCH),
		is_verified: verified,
	}
}

/// Mount the list [`DOMAIN_NAME`] is looked up in by name, and the domain
/// itself, `verified` or not.
async fn mount_domain(server: &MockServer, ids: &Ids, verified: bool) {
	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(setup::success_list(
			ListDomainsInWorkspaceResponse {
				domains: vec![WithId::new(ids.domain, domain(DOMAIN_NAME, verified))],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(setup::success(GetDomainInfoInWorkspaceResponse {
			workspace_domain: WithId::new(ids.domain, domain(DOMAIN_NAME, verified)),
		}))
		.mount(server)
		.await;
}
