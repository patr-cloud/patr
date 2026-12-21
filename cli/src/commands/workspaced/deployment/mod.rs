use clap::Subcommand;
use models::api::workspace::deployment::*;

pub use self::{
	create::CreateDeploymentArgs,
	delete::DeleteDeploymentArgs,
	info::DeploymentInfoArgs,
	list::ListDeploymentsArgs,
	start::StartDeploymentArgs,
	stop::StopDeploymentArgs,
};
use crate::prelude::*;

/// Create a new deployment
mod create;
/// Delete a deployment
mod delete;
/// Print info about a deployment
mod info;
/// List all deployments in the workspace
mod list;
/// Start a deployment
mod start;
/// Stop a deployment
mod stop;

/// All infrastructure related commands (e.g. deployments, databases, etc.)
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum DeploymentCommand {
	/// The commands that can be executed on deployments
	#[command(subcommand, name = "deployment")]
	DeploymentAction(DeploymentActionCommand),
	/// The command to list all deployments in the workspace
	#[command(name = "deployments")]
	ListDeployments(ListDeploymentsArgs),
}

/// The actions that can be performed on a deployment
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum DeploymentActionCommand {
	/// The command to list all deployments in the workspace
	#[command(name = "list")]
	List(ListDeploymentsArgs),
	/// The command to print info about a deployment
	#[command(name = "info", alias = "get", alias = "show")]
	Info(DeploymentInfoArgs),
	/// The command to create a new deployment
	#[command(name = "new", alias = "create", alias = "add", alias = "init")]
	Create(CreateDeploymentArgs),
	/// The command to start a deployment
	#[command(name = "start", alias = "run", alias = "up")]
	Start(StartDeploymentArgs),
	/// The command to stop a deployment
	#[command(name = "stop", alias = "down")]
	Stop(StopDeploymentArgs),
	/// The command to delete a deployment
	#[command(name = "delete", alias = "remove", alias = "rm")]
	Delete(DeleteDeploymentArgs),
}

/// Dispatch a deployment subcommand to its handler.
pub async fn execute(
	command: DeploymentCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use DeploymentActionCommand::*;

	match command {
		DeploymentCommand::DeploymentAction(List(args)) |
		DeploymentCommand::ListDeployments(args) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Info(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Create(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Start(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Stop(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Delete(args)) => args.run(global_args, state).await,
	}
}

impl Searchable for Deployment {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "deployment";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: DeploymentSearchParams {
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
				.deployments
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
