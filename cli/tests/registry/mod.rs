//! Tests for the `patr registry` commands.

pub mod build;
pub mod create;
pub mod delete;
pub mod image;
pub mod info;
pub mod list;
pub mod push;
pub mod tags;
pub mod url;
pub mod usage;

use cli::prelude::*;
use models::api::workspace::container_registry::*;
use time::OffsetDateTime;
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::{
	apply::{mount_repository_info, mount_repository_list, repository},
	setup,
};

/// The repository the tests work on.
const REPOSITORY_NAME: &str = "backend";

/// The IDs the registry tests use.
struct Ids {
	workspace: Uuid,
	repository: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: setup::uuid(1),
			repository: setup::uuid(2),
		}
	}

	/// The path of the repository in the API
	fn route(&self) -> String {
		format!(
			"/workspace/{}/container-registry/{}",
			self.workspace, self.repository
		)
	}

	/// The path of the repository in the registry, which is what the
	/// commands name it by
	fn url(&self) -> String {
		format!("registry.patr.cloud/{}/{REPOSITORY_NAME}", self.workspace)
	}
}

/// Mount the list [`REPOSITORY_NAME`] is looked up in by name, and the
/// repository itself.
async fn mount_repository(server: &MockServer, ids: &Ids) {
	mount_repository_list(server, ids.workspace, ids.repository, REPOSITORY_NAME).await;
	mount_repository_info(server, ids.workspace, ids.repository, REPOSITORY_NAME).await;
}

/// Every request the stub API saw past the read of the workspace, as its
/// method and its path.
async fn routes(server: &MockServer) -> Vec<String> {
	setup::requests_past_workspace(server)
		.await
		.iter()
		.map(|request| format!("{} {}", request.method, request.url.path()))
		.collect()
}
