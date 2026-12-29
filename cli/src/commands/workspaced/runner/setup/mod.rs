use std::{
	collections::BTreeSet,
	fmt::{self, Display, Formatter},
	iter,
	net::IpAddr,
	path::Path,
};

use clap::{Args as ClapArgs, Subcommand, ValueEnum};
use common::prelude::{DatabaseConfig, RunnerSettings};
use docker::prelude::DockerSettings;
use inquire::{CustomType, MultiSelect, Select, Text};
use models::api::workspace::runner::*;
use serde::Serialize;

pub use self::{new::NewRunnerSetupArgs, reconnect::ReconnectRunnerSetupArgs};
use crate::{
	context::{AuthFlags, NoFlags, WorkspaceFlags},
	prelude::*,
	tui::Input,
};

/// Create a new runner and set this host up to run it
mod new;
/// Set this host up to run an existing runner
mod reconnect;

/// The address Docker Swarm listens on unless another is given
const DEFAULT_SWARM_LISTEN_ADDR: &str = "127.0.0.1:2377";

/// The port the ingress takes HTTP traffic on unless another is given
const DEFAULT_HTTP_PORT: u16 = 80;

/// The port the ingress takes HTTPS traffic on unless another is given
const DEFAULT_HTTPS_PORT: u16 = 443;

/// Args for `patr runner setup`.
#[derive(Debug, Clone, ClapArgs)]
pub struct Args {
	/// Whether to create a new runner or reconnect an existing one. Asks if
	/// not given.
	#[command(subcommand)]
	pub action: Option<SetupAction>,
}

/// Whether `patr runner setup` creates a runner or reconnects to one.
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum SetupAction {
	/// Create a new runner in the workspace and set this host up to run it
	New(NewRunnerSetupArgs),
	/// Set this host up to run an existing runner
	Reconnect(ReconnectRunnerSetupArgs),
}

/// How the deployments of a runner are reached from the internet
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "kebab-case")]
pub enum RunnerExposure {
	/// Through a tunnel via Patr, which a self-hosted server doesn't have
	Private,
	/// At the public IP addresses of this machine
	PublicIp,
	/// At a public DNS name that points to this machine
	PublicDns,
}

impl Display for RunnerExposure {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Private => "Private (tunnel via Patr)",
			Self::PublicIp => "Public IP",
			Self::PublicDns => "Public DNS",
		})
	}
}

/// What `patr runner setup` can set up, on the list it asks with
enum SetupChoice {
	/// A runner that doesn't exist yet
	New,
	/// A runner that already exists
	Reconnect,
}

impl Display for SetupChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::New => "New runner",
			Self::Reconnect => "Reconnect as an existing runner",
		})
	}
}

/// A row of the list that the public IP addresses of this machine are ticked
/// on
enum IpChoice {
	/// The address of one of its network interfaces
	Detected(IpAddr),
	/// Asks for the addresses that aren't on the list
	EnterManually,
}

impl Display for IpChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		match self {
			Self::Detected(ip) => write!(f, "{ip}"),
			Self::EnterManually => f.write_str("Enter more manually"),
		}
	}
}

/// JSON output of `patr runner setup`. Never includes the runner's token.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupOutput {
	/// Path the config file was written to.
	pub config_path: String,
	/// The workspace the runner belongs to.
	pub workspace_id: Uuid,
	/// The runner this host is set up to run.
	pub runner_id: Uuid,
	/// The runner's name.
	pub name: String,
}

/// Sets this host up to run a runner, new or existing, by writing the config
/// file used by `patr runner run` and `patr runner service install`.
pub async fn execute(
	args: Args,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	let action = match args.action {
		Some(action) => action,
		None => {
			if !LocalContext::new(state.clone(), &global_args)?.interactable() {
				return Err(AppError::MissingInput {
					flags: vec![MissingFlag {
						flag: "new|reconnect".to_string(),
						description: "Whether to create a new runner or reconnect an existing one"
							.to_string(),
					}],
				});
			}

			let choice = Select::new(
				"What would you like to set up?",
				vec![SetupChoice::New, SetupChoice::Reconnect],
			)
			.prompt()?;

			match choice {
				SetupChoice::New => SetupAction::New(NewRunnerSetupArgs {
					name: None,
					config: None,
					force: false,
					docker_swarm_listen_addr: None,
					ingress_http_listen_port: None,
					ingress_https_listen_port: None,
					runner_exposure_type: None,
					ip_address: vec![],
					dns_name: None,
					context_flags: WorkspaceFlags {
						auth: AuthFlags {
							token: std::env::var("PATR_TOKEN").ok(),
						},
						workspace: std::env::var("PATR_WORKSPACE").ok(),
					},
				}),
				SetupChoice::Reconnect => SetupAction::Reconnect(ReconnectRunnerSetupArgs {
					runner: None,
					runner_token: std::env::var("PATR_RUNNER_TOKEN").ok(),
					workspace: std::env::var("PATR_WORKSPACE").ok(),
					config: None,
					force: false,
					yes: false,
					docker_swarm_listen_addr: None,
					ingress_http_listen_port: None,
					ingress_https_listen_port: None,
					runner_exposure_type: None,
					ip_address: vec![],
					dns_name: None,
					context_flags: NoFlags {},
				}),
			}
		}
	};

	match action {
		SetupAction::New(args) => args.run(global_args, state).await,
		SetupAction::Reconnect(args) => args.run(global_args, state).await,
	}
}

/// What replacing the config at `config_path` does: it belongs to the runner
/// this machine already runs, and switching to another runner removes that
/// one's deployments from it. The runner is named when `user_token` can look
/// it up, which takes a config for `instance`, the one the command talks to,
/// and given by ID otherwise, with the instance when it is for another one.
async fn takeover(
	config_path: &Path,
	instance: &Instance,
	user_token: Option<&BearerToken>,
) -> String {
	let existing = std::fs::read_to_string(config_path)
		.ok()
		.and_then(|config| serde_json::from_str::<RunnerSettings<DockerSettings>>(&config).ok());
	let set_up_for = existing
		.as_ref()
		.filter(|existing| existing.instance != *instance)
		.map(|existing| format!(", which is set up for {}", existing.instance))
		.unwrap_or_default();
	let runner = match (existing, user_token) {
		(
			Some(RunnerSettings {
				instance: existing_instance,
				workspace_id,
				runner_id,
				..
			}),
			Some(user_token),
		) if existing_instance == *instance => Some(
			make_request(
				instance,
				ApiRequest::<GetRunnerInfoRequest>::builder()
					.path(GetRunnerInfoPath {
						workspace_id,
						runner_id,
					})
					.headers(GetRunnerInfoRequestHeaders {
						authorization: user_token.clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await
			.map_or_else(
				|_| runner_id.to_string(),
				|response| response.body.runner.data.name,
			),
		),
		(Some(RunnerSettings { runner_id, .. }), _) => Some(runner_id.to_string()),
		(None, _) => None,
	};

	match runner {
		Some(runner) => format!(
			"This machine already runs runner `{runner}`{set_up_for}.\n\
			 Once the new runner starts, it takes over this host and removes everything `{runner}` \
			 deployed here, including its volumes."
		),
		None => format!(
			"This machine already has a runner config at {}.\n\
			 Once the new runner starts, it takes over this host and removes everything the \
			 previous runner deployed here, including their volumes.",
			config_path.display()
		),
	}
}

/// Why setup won't replace the config at `config_path` without `--force`,
/// which is what [`takeover`] says it does.
async fn another_runners_config(
	config_path: &Path,
	instance: &Instance,
	user_token: Option<&BearerToken>,
) -> AppError {
	AppError::RunnerError(format!(
		"{}\nPass `--force` (`-f`) to switch anyway.",
		takeover(config_path, instance, user_token).await
	))
}

/// The Docker settings of a fresh runner config as they were given on the
/// command line. Each one that wasn't given is asked for.
pub struct SettingsFlags {
	/// The address Docker Swarm listens on
	pub docker_swarm_listen_addr: Option<String>,
	/// The port the ingress takes HTTP traffic on
	pub ingress_http_listen_port: Option<u16>,
	/// The port the ingress takes HTTPS traffic on
	pub ingress_https_listen_port: Option<u16>,
	/// How the deployments are reached
	pub runner_exposure_type: Option<RunnerExposure>,
	/// The public IP addresses of this machine, for [`RunnerExposure::PublicIp`]
	pub ip_address: Option<Vec<String>>,
	/// The public DNS name of this machine, for [`RunnerExposure::PublicDns`]
	pub dns_name: Option<String>,
}

/// The Docker settings of a fresh runner config, each from its flag if it was
/// given. One that wasn't is asked for, or, when the command can't prompt, is
/// its default, and is missing if it has none.
fn prompt_settings(
	ctx: &ServerContext,
	config_path: &Path,
	flags: SettingsFlags,
) -> Result<(DatabaseConfig, DockerSettings), AppError> {
	let SettingsFlags {
		docker_swarm_listen_addr,
		ingress_http_listen_port,
		ingress_https_listen_port,
		runner_exposure_type,
		ip_address,
		dns_name,
	} = flags;

	if runner_exposure_type == Some(RunnerExposure::Private) && !ctx.instance.is_cloud() {
		return Err(AppError::InvalidInput(
			"a private runner is reached through Patr Cloud's tunnel, which a self-hosted server \
			 doesn't have. Use `public-ip` or `public-dns`"
				.to_string(),
		)
		.for_flag("--runner-exposure-type"));
	}

	if ip_address.is_some() && runner_exposure_type != Some(RunnerExposure::PublicIp) {
		return Err(AppError::InvalidInput(
			"it goes with `--runner-exposure-type public-ip`".to_string(),
		)
		.for_flag("--ip-address"));
	}

	if dns_name.is_some() && runner_exposure_type != Some(RunnerExposure::PublicDns) {
		return Err(AppError::InvalidInput(
			"it goes with `--runner-exposure-type public-dns`".to_string(),
		)
		.for_flag("--dns-name"));
	}

	let ip_address = ip_address
		.map(|ip_addresses| {
			ip_addresses
				.iter()
				.map(|ip_address| {
					ip_address.parse::<IpAddr>().map_err(|_| {
						AppError::InvalidInput(format!("`{ip_address}` isn't an IP address"))
							.for_flag("--ip-address")
					})
				})
				.collect::<Result<Vec<_>, _>>()
		})
		.transpose()?;

	let docker_swarm_listen_addr = match docker_swarm_listen_addr {
		Some(docker_swarm_listen_addr) => docker_swarm_listen_addr,
		None if ctx.interactable() => Text::new("Docker Swarm listen address:")
			.with_default(DEFAULT_SWARM_LISTEN_ADDR)
			.with_help_message("The address Docker Swarm will listen on for cluster management")
			.prompt()?,
		None => DEFAULT_SWARM_LISTEN_ADDR.to_string(),
	};

	let ingress_http_listen_port = match ingress_http_listen_port {
		Some(ingress_http_listen_port) => ingress_http_listen_port,
		None if ctx.interactable() => CustomType::<u16>::new("HTTP ingress port:")
			.with_default(DEFAULT_HTTP_PORT)
			.with_help_message("The port the ingress will use for HTTP traffic")
			.prompt()?,
		None => DEFAULT_HTTP_PORT,
	};

	let ingress_https_listen_port = match ingress_https_listen_port {
		Some(ingress_https_listen_port) => ingress_https_listen_port,
		None if ctx.interactable() => CustomType::<u16>::new("HTTPS ingress port:")
			.with_default(DEFAULT_HTTPS_PORT)
			.with_help_message("The port the ingress will use for HTTPS traffic")
			.prompt()?,
		None => DEFAULT_HTTPS_PORT,
	};

	let runner_exposure_type = match runner_exposure_type {
		Some(runner_exposure_type) => runner_exposure_type,
		None if ctx.interactable() => Select::new(
			"How will deployments be reachable?",
			RunnerExposure::value_variants()
				.iter()
				.copied()
				.filter(|exposure| ctx.instance.is_cloud() || *exposure != RunnerExposure::Private)
				.collect(),
		)
		.with_help_message("How your deployments will be reachable from the internet")
		.prompt()?,
		None => Input::new(None).require(
			"--runner-exposure-type",
			"How the deployments will be reachable from the internet",
		)?,
	};

	let runner_exposure_type = match runner_exposure_type {
		RunnerExposure::Private => RunnerExposureType::Private,
		RunnerExposure::PublicIp => RunnerExposureType::PublicIP {
			ip_addresses: match ip_address {
				Some(ip_addresses) => ip_addresses,
				None if ctx.interactable() => {
					// Detect local IPs from network interfaces to offer as choices
					let detected_ips = if_addrs::get_if_addrs()
						.unwrap_or_default()
						.into_iter()
						.map(|iface| iface.ip())
						.filter(|ip| !ip.is_loopback())
						.collect::<BTreeSet<_>>();

					let ip_selections = MultiSelect::new(
						"Select public IP address(es):",
						detected_ips
							.into_iter()
							.map(IpChoice::Detected)
							.chain(iter::once(IpChoice::EnterManually))
							.collect(),
					)
					.with_help_message("Detected IPs from this machine's network interfaces. Select one or more, or choose 'Enter manually'")
					.prompt()?;

					let enter_manually = ip_selections
						.iter()
						.any(|choice| matches!(choice, IpChoice::EnterManually));
					let mut ip_addresses = ip_selections
						.into_iter()
						.filter_map(|choice| match choice {
							IpChoice::Detected(ip) => Some(ip),
							IpChoice::EnterManually => None,
						})
						.collect::<Vec<_>>();

					if enter_manually {
						let ip_input = Text::new("Additional public IP address(es):")
							.with_help_message(
								"Enter additional public IP address(es), comma-separated",
							)
							.prompt()?;

						let manual_ips: Vec<IpAddr> = ip_input
							.split(',')
							.map(|s| {
								s.trim().parse().map_err(|e| {
									AppError::ParseError(format!("Invalid IP address: {e}"))
								})
							})
							.collect::<Result<Vec<_>, _>>()?;
						ip_addresses.extend(manual_ips);
					}

					if ip_addresses.is_empty() {
						return Err(AppError::ParseError(
							"At least one IP address is required".to_string(),
						));
					}

					ip_addresses
				}
				None => Input::new(None)
					.require("--ip-address", "The public IP addresses of this machine")?,
			},
		},
		RunnerExposure::PublicDns => RunnerExposureType::PublicDNS {
			dns_name: match dns_name {
				Some(dns_name) => dns_name,
				None if ctx.interactable() => Text::new("Public DNS name:")
					.with_help_message(
						"The public DNS name that points to this machine (e.g. runner.example.com)",
					)
					.prompt()?,
				None => Input::new(None).require(
					"--dns-name",
					"The public DNS name that points to this machine",
				)?,
			},
		},
	};

	Ok((
		DatabaseConfig {
			file: config_path
				.with_extension("db")
				.to_string_lossy()
				.to_string(),
			connection_limit: 10,
		},
		DockerSettings {
			docker_swarm_listen_addr,
			ingress_http_listen_port,
			ingress_https_listen_port,
			runner_exposure_type,
			enable_ipv6: true,
		},
	))
}
