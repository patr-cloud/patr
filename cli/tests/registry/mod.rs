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

	/// The path of the repository in the registry of [`setup::self_hosted`],
	/// which is at the instance's own address
	fn self_hosted_url(&self) -> String {
		format!(
			"{}/{}/{REPOSITORY_NAME}",
			setup::self_hosted().registry(),
			self.workspace
		)
	}
}

/// Mount the list [`REPOSITORY_NAME`] is looked up in by name, and the
/// repository itself.
async fn mount_repository(server: &MockServer, ids: &Ids) {
	mount_repository_list(server, ids.workspace, ids.repository, REPOSITORY_NAME).await;
	mount_repository_info(server, ids.workspace, ids.repository, REPOSITORY_NAME).await;
}

/// Mount the repository itself where [`setup::self_hosted`] has it. A test
/// gives it by its ID there, so no list is read.
async fn mount_self_hosted_repository(server: &MockServer, ids: &Ids) {
	setup::mount_self_hosted(
		server,
		&ids.route(),
		GetContainerRepositoryInfoResponse {
			repository: repository(REPOSITORY_NAME),
		},
	)
	.await;
}
