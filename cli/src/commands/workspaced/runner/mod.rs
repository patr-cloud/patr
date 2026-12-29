use clap::Subcommand;
use models::api::{GetVersionRequest, GetVersionRequestHeaders, workspace::runner::*};
use semver::Version;

pub use self::{
	current::CurrentRunnerArgs,
	delete::DeleteRunnerArgs,
	deployments::ListRunnerDeploymentsArgs,
	info::RunnerInfoArgs,
	list::ListRunnersArgs,
	logs::RunnerLogsArgs,
	rename::RenameRunnerArgs,
	run::RunRunnerArgs,
	wait::WaitForRunnerArgs,
};
use crate::prelude::*;

/// Print info about the runner configured on this host
mod current;
/// Delete a runner from the workspace
mod delete;
/// List deployments assigned to a specific runner
mod deployments;
/// Print info about a runner in the workspace
mod info;
/// List all runners
mod list;
/// Print the logs of a runner
mod logs;
/// Rename a runner
mod rename;
/// The command to run a configured runner
mod run;
/// Systemd service lifecycle for the runner (install / uninstall / status)
mod service;
/// Set this host up to run a new or existing runner
mod setup;
/// Wait for a runner to connect or disconnect
mod wait;

/// A list of all the commands that can be called on a workspace.
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum RunnerCommand {
	/// The command that can be executed on runner
	#[command(subcommand, name = "runner")]
	RunnerAction(RunnerActionCommand),
	/// The command list all runners in a workspace
	#[command(name = "runners")]
	ListRunners(ListRunnersArgs),
}
/// The action that can be performed on a runner
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum RunnerActionCommand {
	/// Set this host up to run a new or existing runner
	#[command(alias = "configure")]
	Setup(setup::Args),
	/// The command to list all runners for a specific workspace
	#[command(alias = "ls")]
	List(ListRunnersArgs),
	#[command(alias = "exec", alias = "execute", alias = "start")]
	/// Run a configured runner
	Run(RunRunnerArgs),
	/// Systemd service lifecycle for the runner (install / uninstall / status)
	#[command(subcommand)]
	Service(service::ServiceCommand),
	/// Print info about the runner configured on this host
	#[command(alias = "whoami", alias = "status")]
	Current(CurrentRunnerArgs),
	/// Print info about a runner in the workspace
	#[command(alias = "get", alias = "show")]
	Info(RunnerInfoArgs),
	/// Print the logs of a runner
	#[command(alias = "log")]
	Logs(RunnerLogsArgs),
	/// Wait for a runner to connect or disconnect
	Wait(WaitForRunnerArgs),
	/// Rename a runner
	Rename(RenameRunnerArgs),
	/// Delete a runner from the workspace
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteRunnerArgs),
	/// List deployments assigned to a runner
	#[command(alias = "list-deployments", alias = "ls-deployments")]
	Deployments(ListRunnerDeploymentsArgs),
}

/// All commands that are executed on runner related stuff
pub async fn execute(
	command: RunnerCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use RunnerActionCommand::*;
	match command {
		RunnerCommand::RunnerAction(Setup(args)) => setup::execute(args, global_args, state).await,
		RunnerCommand::RunnerAction(List(args)) | RunnerCommand::ListRunners(args) => {
			args.run(global_args, state).await
		}
		RunnerCommand::RunnerAction(Run(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Service(cmd)) => {
			service::execute(cmd, global_args, state).await
		}
		RunnerCommand::RunnerAction(Current(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Info(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Logs(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Wait(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Rename(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Delete(args)) => args.run(global_args, state).await,
		RunnerCommand::RunnerAction(Deployments(args)) => args.run(global_args, state).await,
	}
}

/// Refuses to call the API as the runner that is set up on this host when
/// `--server` names another instance than the one in that runner's config,
/// which is `instance`. The runner's token belongs to that instance, and is
/// never sent to another.
fn check_runner_instance(ctx: &LocalContext, instance: &Instance) -> Result<(), AppError> {
	if ctx.server.as_ref().is_some_and(|server| server != instance) {
		return Err(AppError::InvalidInput(format!(
			"the runner on this host is set up for {instance}, and its token is only used \
			 there. Pass `--server {instance}`"
		))
		.for_flag("--server"));
	}

	Ok(())
}

/// Get the version of the API of `instance`, which is the version a runner
/// should be on
async fn api_version(instance: &Instance) -> Result<Version, AppError> {
	Ok(make_request(
		instance,
		ApiRequest::<GetVersionRequest>::builder()
			.headers(GetVersionRequestHeaders {
				user_agent: constants::USER_AGENT,
			})
			.build(),
	)
	.await?
	.body
	.version)
}

/// Whether a runner is behind the API and should be upgraded.
///
/// `0.0.0` is what a runner has until it first reports a version, and a
/// runner that has never connected has nothing to upgrade, so neither is
/// called outdated.
fn is_outdated(runner: &Runner, api_version: &Version) -> bool {
	runner.version != Version::new(0, 0, 0) &&
		runner.last_seen.is_some() &&
		runner.version < *api_version
}

/// The version of a runner as text, saying when it is behind the API
fn version_text(runner: &Runner, api_version: &Version) -> String {
	if runner.version == Version::new(0, 0, 0) {
		"Unknown".to_string()
	} else if is_outdated(runner, api_version) {
		format!("{} (update available)", runner.version)
	} else {
		runner.version.to_string()
	}
}

impl Searchable for Runner {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "runner";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListRunnersForWorkspaceRequest>::builder()
				.path(ListRunnersForWorkspacePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListRunnersForWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: RunnerSearchParams {
						name: (!query.is_empty()).then(|| query.to_string()),
						..Default::default()
					},
					sort: Default::default(),
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page,
					additional_query: (),
				})
				.build(),
		)
		.await?;

		Ok(Page {
			total: response.headers.total_count.0,
			items: response
				.body
				.runners
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
