//! Tests for the `patr secret` commands.

pub mod create;
pub mod delete;
pub mod info;
pub mod list;
pub mod update;

use cli::prelude::*;
use models::api::workspace::secret::*;
use time::OffsetDateTime;
use wiremock::{
	Mock,
	MockServer,
	matchers::{method, path},
};

use crate::setup;

/// The secret the tests work on.
const SECRET_NAME: &str = "db-password";

/// The IDs the secret tests use.
struct Ids {
	workspace: Uuid,
	secret: Uuid,
}

impl Ids {
	fn new() -> Self {
		Self {
			workspace: setup::uuid(1),
			secret: setup::uuid(2),
		}
	}

	/// The path of the workspace's secrets in the API
	fn list_route(&self) -> String {
		format!("/workspace/{}/secret", self.workspace)
	}

	/// The path of the secret in the API
	fn route(&self) -> String {
		format!("{}/{}", self.list_route(), self.secret)
	}
}

/// A secret with the given name.
fn secret(name: &str) -> Secret {
	Secret {
		name: name.to_string(),
		created: OffsetDateTime::UNIX_EPOCH,
		last_updated: OffsetDateTime::UNIX_EPOCH,
	}
}

/// Mount the list [`SECRET_NAME`] is looked up in by name, and the secret
/// itself.
async fn mount_secret(server: &MockServer, ids: &Ids) {
	Mock::given(method("GET"))
		.and(path(ids.list_route()))
		.respond_with(setup::success_list(
			ListSecretsForWorkspaceResponse {
				secrets: vec![WithId::new(ids.secret, secret(SECRET_NAME))],
			},
			1,
		))
		.mount(server)
		.await;
	Mock::given(method("GET"))
		.and(path(ids.route()))
		.respond_with(setup::success(GetSecretInfoResponse {
			secret: WithId::new(ids.secret, secret(SECRET_NAME)),
		}))
		.mount(server)
		.await;
}

/// Mount `PATCH /workspace/{id}/secret/{secret_id}`.
async fn mount_update(server: &MockServer, ids: &Ids) {
	Mock::given(method("PATCH"))
		.and(path(ids.route()))
		.respond_with(setup::success(UpdateSecretResponse))
		.mount(server)
		.await;
}
