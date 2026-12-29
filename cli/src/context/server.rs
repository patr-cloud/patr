use std::ops::Deref;

use models::api::{DeploymentType, GetApiEnvironmentRequest, GetApiEnvironmentRequestHeaders};

use super::NoFlags;
use crate::prelude::*;

/// The context of a command that talks to a server
#[derive(Debug, Clone)]
pub struct ServerContext {
	/// The part every context has
	pub local: LocalContext,
	/// The server the command talks to
	pub instance: Instance,
}

impl ServerContext {
	/// Fails as a command that has no login for its server, with an error
	/// that says where this machine is logged in
	pub fn not_logged_in(&self) -> Result<!, AppError> {
		Err(AppError::NotLoggedIn {
			server: self.instance.clone(),
			others: self
				.state
				.servers
				.iter()
				.map(|server| server.instance.clone())
				.collect(),
		})
	}

	/// Asks a self-hosted instance whether it is one, before a command saves
	/// it or sends a token to it. Nothing is sent with this but the question,
	/// and Patr Cloud isn't asked.
	pub async fn check_server(&self) -> Result<(), AppError> {
		let Self { instance, .. } = self;

		if instance.is_cloud() {
			return Ok(());
		}

		let deployment_type = make_request(
			instance,
			ApiRequest::<GetApiEnvironmentRequest>::builder()
				.headers(GetApiEnvironmentRequestHeaders {
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await
		.map_err(|error| {
			AppError::InvalidInput(format!(
				"{instance} didn't answer as a Patr server ({}). Give the address its dashboard \
				 is opened at",
				sanitise(&error.body.message)
			))
			.for_flag("--server")
		})?
		.body
		.deployment_type;

		match deployment_type {
			DeploymentType::SelfHosted { .. } => Ok(()),
			DeploymentType::Cloud => Err(AppError::InvalidInput(format!(
				"{instance} answered as Patr Cloud, not as a self-hosted server. Leave --server \
				 out to use Patr Cloud"
			))
			.for_flag("--server")),
		}
	}
}

impl Context for ServerContext {
	type Flags = NoFlags;

	/// The server is the one `--server` named, or else the only one this
	/// machine is logged in to, or Patr Cloud when it is logged in to none.
	/// Logged in to several, the command has to be told which.
	async fn build(flags: Self::Flags, local: LocalContext) -> Result<Self, AppError> {
		let NoFlags {} = flags;

		let instance = match (&local.server, local.state.servers.as_slice()) {
			(Some(server), _) => server.clone(),
			(None, []) => Instance::Cloud,
			(None, [server]) => server.instance.clone(),
			(None, servers) => {
				return Err(AppError::ServerRequired {
					servers: servers
						.iter()
						.map(|server| server.instance.clone())
						.collect(),
				});
			}
		};

		Ok(Self { local, instance })
	}
}

impl Deref for ServerContext {
	type Target = LocalContext;

	fn deref(&self) -> &Self::Target {
		&self.local
	}
}
