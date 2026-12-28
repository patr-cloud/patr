use std::{
	fmt::{self, Display, Formatter},
	fs::{OpenOptions, Permissions},
	io::Write,
	os::unix::fs::{OpenOptionsExt, PermissionsExt},
	path::PathBuf,
	str::FromStr,
};

use common::prelude::{RunnerSettings, RunningEnvironment};
use docker::prelude::DockerSettings;
use inquire::{Password, PasswordDisplayMode, Select, Text};
use models::api::workspace::runner::*;

use super::{RunnerExposure, SettingsFlags, SetupOutput, another_runners_config, prompt_settings};
use crate::{
	context::{AuthFlags, WorkspaceFlags},
	prelude::*,
	tui::Input,
};

/// A runner on the list that the one to reconnect is picked from
struct RunnerChoice {
	/// The runner's ID
	id: Uuid,
	/// What it is listed as: its name, which says when it is the one this
	/// host is already set up to run
	shown: String,
}

impl Display for RunnerChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.shown)
	}
}

/// Set this host up to run an existing runner
#[derive(Command)]
#[command(form = false)]
pub struct ReconnectRunnerSetup {
	/// The runner to reconnect, by name or ID. Without logging in, it has to be
	/// its ID.
	#[tui(text, positional)]
	pub runner: Option<String>,
	/// The runner's token (`patr_rn_…`). Without it, a logged-in CLI
	/// regenerates the token, and a logged-out one asks for it.
	#[tui(secret, env = "PATR_RUNNER_TOKEN")]
	pub runner_token: Option<String>,
	/// The workspace of the runner, by ID or name, instead of the current one.
	/// Without logging in, it has to be its ID.
	#[tui(text, short = 'w', env = "PATR_WORKSPACE")]
	pub workspace: Option<String>,
	/// Path to write the config file to (defaults to the standard location)
	#[tui(file, short = 'c')]
	pub config: Option<PathBuf>,
	/// Replace an existing config that belongs to a different runner
	#[tui(flag, short = 'f')]
	pub force: bool,
	/// Regenerate the runner's token without asking
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
	/// The address Docker Swarm listens on for cluster management (defaults to
	/// `127.0.0.1:2377`)
	///
	/// This and the settings after it are for a host that has no config for
	/// the runner yet. Reconnecting the runner it already runs keeps its
	/// settings, and they are left out.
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

impl Command for ReconnectRunnerSetup {
	type Context = LocalContext;
	type Output = Output<SetupOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			runner,
			runner_token,
			workspace,
			config,
			force,
			yes,
			docker_swarm_listen_addr,
			ingress_http_listen_port,
			ingress_https_listen_port,
			runner_exposure_type,
			ip_address,
			dns_name,
		} = self;

		let config_path = config.unwrap_or_else(crate::utils::runner_config_path);

		let existing = std::fs::read_to_string(&config_path)
			.ok()
			.and_then(|config| {
				serde_json::from_str::<RunnerSettings<DockerSettings>>(&config).ok()
			});

		ctx.check_server().await?;

		if ctx.state.is_logged_in() && !ctx.is_logged_in() {
			eprintln!(
				"The saved login is for {}, so it isn't used with {}.",
				ctx.state.instance, ctx.instance
			);
		}

		// A runner token can't list workspaces, so without a login the
		// workspace has to be given by ID.
		let user = if ctx.is_logged_in() {
			Some(
				WorkspaceContext::build(
					WorkspaceFlags {
						auth: AuthFlags { token: None },
						workspace: workspace.clone(),
					},
					ctx.clone(),
				)
				.await?,
			)
		} else {
			None
		};
		let workspace_id = match &user {
			Some(user) => user.workspace_id,
			None => {
				let workspace = match workspace {
					Some(workspace) => workspace,
					None if ctx.interactable() => Text::new("Workspace ID:").prompt()?,
					None => Input::new(None)
						.require("--workspace", "The ID of the workspace of the runner")?,
				};
				workspace.parse::<Uuid>().map_err(|_| {
					AppError::ParseError(format!(
						"`{workspace}` isn't a workspace ID. Without logging in, the workspace must be given by ID."
					))
				})?
			}
		};

		// The runner this machine already runs, if it's in this workspace of
		// this instance.
		let configured_runner_id = existing
			.as_ref()
			.filter(|config| config.instance == ctx.instance && config.workspace_id == workspace_id)
			.map(|config| config.runner_id);

		let runner_id = match (runner, &user) {
			(Some(runner), Some(user)) => crate::tui::resolve::<Runner>(user, &(), &runner)
				.await
				.map_err(|error| error.for_flag("<RUNNER>"))?,
			(Some(runner), None) => runner.parse::<Uuid>().map_err(|_| {
				AppError::ParseError(format!(
					"`{runner}` isn't a runner ID. Without logging in, the runner must be given by ID."
				))
			})?,
			(None, _) if !ctx.interactable() => {
				Input::new(None).require("<RUNNER>", "The runner to reconnect")?
			}
			(None, Some(user)) => {
				let runners = every_page(async |page| {
					let response = make_request(
						&ctx.instance,
						ApiRequest::<ListRunnersForWorkspaceRequest>::builder()
							.path(ListRunnersForWorkspacePath { workspace_id })
							.headers(ListRunnersForWorkspaceRequestHeaders {
								authorization: user.actor.token().clone(),
								user_agent: constants::USER_AGENT,
							})
							.query(ListResourceQuery {
								page,
								count: ListResourceQuery::DEFAULT_PAGE_SIZE,
								search: Default::default(),
								sort: Default::default(),
								additional_query: (),
							})
							.build(),
					)
					.await?;

					Ok((response.body.runners, response.headers.total_count.0))
				})
				.await?;

				if runners.is_empty() {
					return Err(AppError::RunnerError(
						"This workspace has no runners. Run `patr runner setup new` to create one."
							.to_string(),
					));
				}

				let choices = runners
					.into_iter()
					.map(|runner| RunnerChoice {
						shown: if Some(runner.id) == configured_runner_id {
							format!("{} (this machine)", runner.name)
						} else {
							runner.data.name
						},
						id: runner.id,
					})
					.collect::<Vec<_>>();
				let starting_cursor = choices
					.iter()
					.position(|choice| Some(choice.id) == configured_runner_id)
					.unwrap_or(0);

				Select::new("Select the runner to reconnect:", choices)
					.with_starting_cursor(starting_cursor)
					.prompt()?
					.id
			}
			(None, None) => {
				let runner = Text::new("Runner ID:").prompt()?;
				runner
					.parse::<Uuid>()
					.map_err(|_| AppError::ParseError(format!("`{runner}` isn't a runner ID")))?
			}
		};

		// Another runner's config is replaced only with `--force`. This same
		// runner's is kept, and only gets the new token.
		if let Some(existing) = existing
			.as_ref()
			.filter(|existing| existing.instance != ctx.instance)
		{
			eprintln!(
				"The runner on this host is set up for {}. This sets it up for {}.",
				existing.instance, ctx.instance
			);
		}
		let existing = existing.filter(|_| configured_runner_id == Some(runner_id));
		if existing.is_none() && config_path.exists() && !force {
			return Err(another_runners_config(
				&config_path,
				&ctx.instance,
				user.as_ref().map(|user| user.actor.token()),
			)
			.await);
		}

		// Without a token, a logged-in CLI regenerates it below, and a logged-out
		// one asks for it.
		let runner_token = match (runner_token, &user) {
			(None, Some(_)) => None,
			(runner_token, _) => {
				let runner_token = match runner_token {
					Some(runner_token) => runner_token,
					None if ctx.interactable() => Password::new("Runner token:")
						.with_display_mode(PasswordDisplayMode::Masked)
						.with_help_message(
							"Shown once when the runner is created or its token is regenerated",
						)
						.without_confirmation()
						.prompt()?,
					None => Input::new(None)
						.require("--runner-token", "The runner's token (`patr_rn_…`)")?,
				};
				if !runner_token.starts_with("patr_rn_") {
					return Err(AppError::ParseError(
						"That isn't a runner token. A runner's token starts with `patr_rn_`."
							.to_string(),
					));
				}
				Some(BearerToken::from_str(&runner_token)?)
			}
		};

		// With a runner token, this also checks the token belongs to the runner.
		let name = make_request(
			&ctx.instance,
			ApiRequest::<GetRunnerInfoRequest>::builder()
				.path(GetRunnerInfoPath {
					workspace_id,
					runner_id,
				})
				.headers(GetRunnerInfoRequestHeaders {
					authorization: runner_token
						.clone()
						.or_else(|| user.as_ref().map(|user| user.actor.token().clone()))
						.expect("a runner token, or a login to regenerate one"),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.runner
		.data
		.name;

		if runner_token.is_none() {
			eprintln!(
				"This regenerates the token for runner `{name}`. The machine running it now \
				 disconnects within 30 seconds and stays offline until it's given the new token. \
				 Its deployments keep running and nothing is redeployed, but if it uses a private \
				 tunnel, their URLs are down until it reconnects."
			);
			ctx.confirm(
				&match &user {
					Some(user) => format!(
						"Regenerate the token of the runner `{name}` in the workspace `{}`?",
						user.workspace_name
					),
					None => format!("Regenerate the token of the runner `{name}`?"),
				},
				&yes,
			)?;
		}

		let token_only = existing.is_some();
		let (database, data) = match existing {
			Some(existing) => (existing.database, existing.data),
			None => prompt_settings(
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
			)?,
		};

		// Regenerated only after every question, so an aborted prompt doesn't
		// disconnect the runner.
		let api_token = match runner_token {
			Some(runner_token) => runner_token,
			None => {
				let token = make_request(
					&ctx.instance,
					ApiRequest::<RegenerateRunnerTokenRequest>::builder()
						.path(RegenerateRunnerTokenPath {
							workspace_id,
							runner_id,
						})
						.headers(RegenerateRunnerTokenRequestHeaders {
							authorization: user
								.as_ref()
								.expect("only regenerated when logged in")
								.actor
								.token()
								.clone(),
							user_agent: constants::USER_AGENT,
						})
						.build(),
				)
				.await?
				.body
				.token;
				BearerToken::from_str(&token)?
			}
		};

		let config = RunnerSettings {
			instance: ctx.instance.clone(),
			workspace_id,
			runner_id,
			api_token,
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
			text: if token_only {
				format!(
					"Updated the token for runner `{name}` in {}.\n\
					 If it runs as a service, restart it to use the new token:\n\
					 sudo systemctl restart patr-docker-runner",
					config_path.display()
				)
			} else {
				format!(
					"Runner `{name}` is set up. Config written to {}.\n\
					 Run it with `patr runner run`, or install it as a service with \
					 `patr runner service install`.",
					config_path.display()
				)
			},
			json: SetupOutput {
				config_path: config_path.display().to_string(),
				workspace_id,
				runner_id,
				name,
			},
		})
	}
}
