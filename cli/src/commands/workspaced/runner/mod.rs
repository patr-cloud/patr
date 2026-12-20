use clap::Subcommand;
use models::api::workspace::runner::*;

pub use self::{
	current::CurrentRunnerArgs,
	deployments::ListRunnerDeploymentsArgs,
	list::ListRunnersArgs,
	run::RunRunnerArgs,
};
use crate::prelude::*;

/// Print info about the runner configured on this host
mod current;
/// List deployments assigned to a specific runner
mod deployments;
/// List all runners
mod list;
/// The command to run a configured runner
mod run;
/// Systemd service lifecycle for the runner (install / uninstall / status)
mod service;
/// Set this host up to run a new or existing runner
mod setup;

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
	#[command(alias = "whoami", alias = "info", alias = "status")]
	Current(CurrentRunnerArgs),
	/// List deployments assigned to a runner
	#[command(alias = "list-deployments", alias = "ls-deployments")]
	Deployments(ListRunnerDeploymentsArgs),
}

/// All commands that are executed on runner related stuff
pub async fn execute(
	command: RunnerCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<CommandOutput, AppError> {
	use RunnerActionCommand::*;
	match command {
		RunnerCommand::RunnerAction(Setup(args)) => setup::execute(args, global_args, state).await,
		RunnerCommand::RunnerAction(List(args)) | RunnerCommand::ListRunners(args) => {
			args.run(global_args, state).await.map(CommandOutput::from)
		}
		RunnerCommand::RunnerAction(Run(args)) => {
			args.run(global_args, state).await.map(CommandOutput::from)
		}
		RunnerCommand::RunnerAction(Service(cmd)) => {
			service::execute(cmd, global_args, state).await
		}
		RunnerCommand::RunnerAction(Current(args)) => {
			args.run(global_args, state).await.map(CommandOutput::from)
		}
		RunnerCommand::RunnerAction(Deployments(args)) => {
			args.run(global_args, state).await.map(CommandOutput::from)
		}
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
