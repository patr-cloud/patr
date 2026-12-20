use std::{collections::BTreeSet, iter, net::IpAddr, path::Path};

use clap::{Args as ClapArgs, Subcommand};
use common::prelude::{DatabaseConfig, RunnerSettings};
use docker::prelude::DockerSettings;
use inquire::{CustomType, MultiSelect, Select, Text};
use models::api::workspace::runner::*;
use serde::Serialize;

pub use self::{new::NewRunnerSetupArgs, reconnect::ReconnectRunnerSetupArgs};
use crate::{
	context::{AuthFlags, NoFlags, WorkspaceFlags},
	prelude::*,
};

/// Create a new runner and set this host up to run it
mod new;
/// Set this host up to run an existing runner
mod reconnect;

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
) -> Result<CommandOutput, AppError> {
	let action = args.action.unwrap_or_else(|| {
		const NEW: &str = "New runner";
		const RECONNECT: &str = "Reconnect as an existing runner";

		let selection = Select::new("What would you like to set up?", vec![NEW, RECONNECT])
			.prompt()
			.expect_tty("Failed to read setup action");
		if selection == NEW {
			SetupAction::New(NewRunnerSetupArgs {
				name: None,
				config: None,
				force: false,
				yes: false,
				interactive: false,
				context_flags: WorkspaceFlags {
					auth: AuthFlags {
						token: std::env::var("PATR_TOKEN").ok(),
					},
					workspace: std::env::var("PATR_WORKSPACE").ok(),
				},
			})
		} else {
			SetupAction::Reconnect(ReconnectRunnerSetupArgs {
				runner: None,
				runner_token: std::env::var("PATR_RUNNER_TOKEN").ok(),
				workspace: std::env::var("PATR_WORKSPACE").ok(),
				config: None,
				force: false,
				yes: false,
				context_flags: NoFlags {},
			})
		}
	});

	match action {
		SetupAction::New(args) => args.run(global_args, state).await.map(CommandOutput::from),
		SetupAction::Reconnect(args) => args.run(global_args, state).await.map(CommandOutput::from),
	}
}

/// Why setup won't replace the config at `config_path` without `--force`: it
/// belongs to the runner this machine already runs, and switching to another
/// runner removes that one's deployments from it. The runner is named when
/// `user_token` can look it up, and given by ID otherwise.
async fn another_runners_config(config_path: &Path, user_token: Option<&BearerToken>) -> AppError {
	let existing = std::fs::read_to_string(config_path)
		.ok()
		.and_then(|config| serde_json::from_str::<RunnerSettings<DockerSettings>>(&config).ok());
	let runner = match (existing, user_token) {
		(
			Some(RunnerSettings {
				workspace_id,
				runner_id,
				..
			}),
			Some(user_token),
		) => Some(
			make_request(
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
		(Some(RunnerSettings { runner_id, .. }), None) => Some(runner_id.to_string()),
		(None, _) => None,
	};

	AppError::RunnerError(match runner {
		Some(runner) => format!(
			"This machine already runs runner `{runner}`.\n\
			 Once the new runner starts, it takes over this host and removes everything `{runner}` \
			 deployed here, including its volumes.\n\
			 Pass `--force` (`-f`) to switch anyway."
		),
		None => format!(
			"This machine already has a runner config at {}.\n\
			 Once the new runner starts, it takes over this host and removes everything the \
			 previous runner deployed here, including their volumes.\n\
			 Pass `--force` (`-f`) to switch anyway.",
			config_path.display()
		),
	})
}

/// Warns that the new runner takes over this host and removes what the runner
/// it replaces deployed here, then asks to go ahead unless `yes` was given.
/// Runs once `--force` lets setup replace another runner's config.
fn confirm_takeover(ctx: &LocalContext, yes: &Confirmation) -> Result<(), AppError> {
	eprintln!(
		"This replaces the runner configured on this host. Once the new runner starts, it takes \
		 over this host and removes everything the previous runner deployed here, including \
		 their volumes."
	);

	ctx.confirm("Continue?", yes)
}

/// Asks the Docker questions for a fresh runner config.
fn prompt_settings(config_path: &Path) -> Result<(DatabaseConfig, DockerSettings), AppError> {
	let docker_swarm_listen_addr = Text::new("Docker Swarm listen address:")
		.with_default("127.0.0.1:2377")
		.with_help_message("The address Docker Swarm will listen on for cluster management")
		.prompt()
		.expect_tty("Failed to read swarm address");

	let ingress_http_listen_port = CustomType::<u16>::new("HTTP ingress port:")
		.with_default(80)
		.with_help_message("The port the ingress will use for HTTP traffic")
		.prompt()
		.expect_tty("Failed to read HTTP port");

	let ingress_https_listen_port = CustomType::<u16>::new("HTTPS ingress port:")
		.with_default(443)
		.with_help_message("The port the ingress will use for HTTPS traffic")
		.prompt()
		.expect_tty("Failed to read HTTPS port");

	let exposure_selection = Select::new(
		"How will deployments be reachable?",
		vec!["Private (tunnel via Patr)", "Public IP", "Public DNS"],
	)
	.with_help_message("How your deployments will be reachable from the internet")
	.prompt()
	.expect_tty("Failed to read exposure type");

	let runner_exposure_type = if exposure_selection.starts_with("Private") {
		RunnerExposureType::Private
	} else if exposure_selection == "Public IP" {
		// Detect local IPs from network interfaces to offer as choices
		let detected_ips = if_addrs::get_if_addrs()
			.unwrap_or_default()
			.into_iter()
			.map(|iface| iface.ip())
			.filter(|ip| !ip.is_loopback())
			.collect::<BTreeSet<_>>()
			.into_iter()
			.collect::<Vec<_>>();

		const ENTER_MANUALLY: &str = "Enter more manually";

		let ip_selections = MultiSelect::new(
			"Select public IP address(es):",
			detected_ips
				.iter()
				.map(|ip| ip.to_string())
				.chain(iter::once(ENTER_MANUALLY.to_string()))
				.collect(),
		)
		.with_help_message("Detected IPs from this machine's network interfaces. Select one or more, or choose 'Enter manually'")
		.prompt()
		.expect_tty("Failed to read IP selection");

		let mut ip_addresses = ip_selections
			.iter()
			.filter(|s| *s != ENTER_MANUALLY)
			.map(|s| {
				s.parse()
					.map_err(|e| AppError::ParseError(format!("Invalid IP address: {e}")))
			})
			.collect::<Result<Vec<_>, _>>()?;

		if ip_selections.iter().any(|s| s == ENTER_MANUALLY) {
			let ip_input = Text::new("Additional public IP address(es):")
				.with_help_message("Enter additional public IP address(es), comma-separated")
				.prompt()
				.expect_tty("Failed to read IP addresses");

			let manual_ips: Vec<IpAddr> = ip_input
				.split(',')
				.map(|s| {
					s.trim()
						.parse()
						.map_err(|e| AppError::ParseError(format!("Invalid IP address: {e}")))
				})
				.collect::<Result<Vec<_>, _>>()?;
			ip_addresses.extend(manual_ips);
		}

		if ip_addresses.is_empty() {
			return Err(AppError::ParseError(
				"At least one IP address is required".to_string(),
			));
		}

		RunnerExposureType::PublicIP { ip_addresses }
	} else {
		let dns_name = Text::new("Public DNS name:")
			.with_help_message(
				"The public DNS name that points to this machine (e.g. runner.example.com)",
			)
			.prompt()
			.expect_tty("Failed to read DNS name");
		RunnerExposureType::PublicDNS { dns_name }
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
