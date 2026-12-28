use clap::Subcommand;
use models::api::{user::*, workspace::Workspace};

pub use self::{
	create::CreateWorkspaceArgs,
	delete::DeleteWorkspaceArgs,
	info::WorkspaceInfoArgs,
	list::ListWorkspacesArgs,
	rename::RenameWorkspaceArgs,
	switch::SwitchWorkspaceArgs,
};
use crate::prelude::*;

/// The command to create a new workspace
mod create;
/// The command to delete a workspace
mod delete;
/// The command to print info about a workspace
mod info;
/// The command to list all workspaces that the user is a part of
mod list;
/// The command to rename a workspace
mod rename;
/// The command to switch between workspace contexts
mod switch;

/// All commands that are executed on a workspace
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum WorkspaceCommand {
	/// The actions that can be performed on a workspace
	#[command(subcommand, name = "workspace")]
	WorkspaceAction(WorkspaceActionCommand),
	/// The command to switch between workspace contexts
	#[command(subcommand)]
	Context(ContextCommand),
	/// The command to list all workspaces that the user is a part of
	#[command(name = "workspaces")]
	ListWorkspaces(ListWorkspacesArgs),
}

/// The actions that can be performed on a workspace
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum WorkspaceActionCommand {
	/// The command to create a new workspace
	#[command(alias = "new")]
	Create(CreateWorkspaceArgs),
	/// The command to switch between workspace contexts
	Switch(SwitchWorkspaceArgs),
	/// The command to list all workspaces that the user is a part of
	#[command(alias = "ls")]
	List(ListWorkspacesArgs),
	/// The command to rename a workspace
	Rename(RenameWorkspaceArgs),
	/// The command to print info about a workspace
	#[command(alias = "get", alias = "show")]
	Info(WorkspaceInfoArgs),
	/// The command to delete a workspace
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteWorkspaceArgs),
}

/// The utility command to switch between workspace contexts
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ContextCommand {
	/// The command to switch between workspace contexts
	Switch(SwitchWorkspaceArgs),
}

/// The list of all commands that can be executed on a workspace
pub async fn execute(
	command: WorkspaceCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use WorkspaceActionCommand::*;

	match command {
		WorkspaceCommand::WorkspaceAction(Create(args)) => args.run(global_args, state).await,
		WorkspaceCommand::WorkspaceAction(Switch(args)) |
		WorkspaceCommand::Context(ContextCommand::Switch(args)) => args.run(global_args, state).await,
		WorkspaceCommand::WorkspaceAction(List(args)) | WorkspaceCommand::ListWorkspaces(args) => {
			args.run(global_args, state).await
		}
		WorkspaceCommand::WorkspaceAction(Rename(args)) => args.run(global_args, state).await,
		WorkspaceCommand::WorkspaceAction(Info(args)) => args.run(global_args, state).await,
		WorkspaceCommand::WorkspaceAction(Delete(args)) => args.run(global_args, state).await,
	}
}

impl Searchable for Workspace {
	type Context = AuthContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "workspace";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		_query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		if page > 0 {
			return Ok(Page {
				items: Vec::new(),
				total: 0,
			});
		}

		let workspaces = make_request(
			&ctx.instance,
			ApiRequest::<ListUserWorkspacesRequest>::builder()
				.headers(ListUserWorkspacesRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspaces;

		Ok(Page {
			total: workspaces.len(),
			items: workspaces
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
