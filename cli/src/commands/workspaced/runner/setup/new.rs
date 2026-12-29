use std::{
	fs::{OpenOptions, Permissions},
	io::Write,
	os::unix::fs::{OpenOptionsExt, PermissionsExt},
	path::PathBuf,
	str::FromStr,
};

use common::prelude::{RunnerSettings, RunningEnvironment};
use models::api::workspace::runner::*;

use super::{
	RunnerExposure,
	SettingsFlags,
	SetupOutput,
	another_runners_config,
	prompt_settings,
	takeover,
};
use crate::prelude::*;

/// Create a new runner in the workspace and set this host up to run it
#[derive(Command)]
pub struct NewRunnerSetup {
	/// The name of the new runner
	#[tui(text, positional)]
	pub name: String,
	/// Path to write the config file to (defaults to the standard location)
	#[tui(file, short = 'c')]
	pub config: Option<PathBuf>,
	/// Replace an existing config that belongs to a different runner
	#[tui(flag, short = 'f')]
	pub force: bool,
	/// The address Docker Swarm listens on for cluster management (defaults to
	/// `127.0.0.1:2377`)
	#[tui(text, alias = "swarm-listen-addr")]
	pub docker_swarm_listen_addr: Option<String>,
	/// The port the ingress takes HTTP traffic on (defaults to 80)
	#[tui(number, alias = "http-port")]
	pub ingress_http_listen_port: Option<u16>,
	/// The port the ingress takes HTTPS traffic on (defaults to 443)
	#[tui(number, alias = "https-port")]
	pub ingress_https_listen_port: Option<u16>,
	/// How the deployments will be reachable from the internet
	#[tui(select, alias = "exposure")]
	pub runner_exposure_type: Option<RunnerExposure>,
	/// The public IP addresses of this machine, with `--runner-exposure-type
	/// public-ip`
	#[tui(list(text), alias = "ip-addresses")]
	pub ip_address: Option<Vec<String>>,
	/// The public DNS name that points to this machine, with
	/// `--runner-exposure-type public-dns`
	#[tui(text)]
	pub dns_name: Option<String>,
}

impl Command for NewRunnerSetup {
	type Context = WorkspaceContext;
	type Output = Output<SetupOutput>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		ctx.check_server().await?;

		let config_path = inputs
			.config
			.get()
			.cloned()
			.unwrap_or_else(crate::utils::runner_config_path);

		if config_path.exists() && inputs.force.get() != Some(&true) {
			return Err(another_runners_config(
				&config_path,
				&ctx.instance,
				Some(ctx.actor.token()),
			)
			.await);
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			name,
			config,
			force,
			docker_swarm_listen_addr,
			ingress_http_listen_port,
			ingress_https_listen_port,
			runner_exposure_type,
			ip_address,
			dns_name,
		} = self;

		let config_path = config.unwrap_or_else(crate::utils::runner_config_path);

		if config_path.exists() {
			if !force {
				return Err(another_runners_config(
					&config_path,
					&ctx.instance,
					Some(ctx.actor.token()),
				)
				.await);
			}
			eprintln!("{}", takeover(&config_path, &ctx.instance, None).await);
		}

		// Ask everything before creating the runner, so an aborted prompt doesn't
		// leave an unused runner behind.
		let (database, data) = prompt_settings(
			ctx,
			&config_path,
			SettingsFlags {
				docker_swarm_listen_addr,
				ingress_http_listen_port,
				ingress_https_listen_port,
				runner_exposure_type,
				ip_address,
				dns_name,
			},
		)?;

		let CreateRunnerResponse { id, token } = make_request(
			&ctx.instance,
			ApiRequest::<CreateRunnerRequest>::builder()
				.path(CreateRunnerPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateRunnerRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateRunnerRequest { name: name.clone() })
				.build(),
		)
		.await?
		.body;

		let config = RunnerSettings {
			instance: ctx.instance.clone(),
			workspace_id: ctx.workspace_id,
			runner_id: id.id,
			api_token: BearerToken::from_str(&token)?,
			user_agent: constants::USER_AGENT,
			environment: if cfg!(debug_assertions) {
				RunningEnvironment::Development
			} else {
				RunningEnvironment::Production
			},
			database,
			data,
		};

		let json = serde_json::to_string_pretty(&config)
			.map_err(|e| AppError::ParseError(format!("Failed to serialize config: {e}")))?;

		if let Some(parent) = config_path.parent() {
			std::fs::create_dir_all(parent).map_err(|e| {
				AppError::ParseError(format!("Failed to create config directory: {e}"))
			})?;
		}

		// The config holds the runner's token, so only its owner can read it.
		OpenOptions::new()
			.write(true)
			.create(true)
			.truncate(true)
			.mode(0o600)
			.open(&config_path)
			.and_then(|mut file| {
				file.set_permissions(Permissions::from_mode(0o600))?;
				file.write_all(json.as_bytes())
			})
			.map_err(|e| AppError::ParseError(format!("Failed to write config file: {e}")))?;

		Ok(Output {
			text: format!(
				"Runner `{name}` is set up. Config written to {}.\n\
				 Run it with `patr runner run`, or install it as a service with \
				 `patr runner service install`.",
				config_path.display()
			),
			json: SetupOutput {
				config_path: config_path.display().to_string(),
				workspace_id: ctx.workspace_id,
				runner_id: id.id,
				name,
			},
		})
	}
}
