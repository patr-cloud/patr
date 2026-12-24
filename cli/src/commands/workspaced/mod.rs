use clap::Subcommand;

use self::{
	container_registry::ContainerRegistryCommand,
	deployment::DeploymentCommand,
	domain::DomainCommand,
	managed_url::ManagedUrlCommand,
	member::MemberCommand,
	permission::PermissionCommand,
	role::RoleCommand,
	runner::RunnerCommand,
	secret::SecretCommand,
	service_account::ServiceAccountCommand,
	workspace::WorkspaceCommand,
};
use crate::prelude::*;

/// All container registry related commands
mod container_registry;
/// All deployment related commands (e.g. list, create, etc.)
mod deployment;
/// All domain related commands
mod domain;
/// All managed URL related commands
mod managed_url;
/// All member related commands
mod member;
/// All permission related commands
mod permission;
/// All role related commands
mod role;
/// The resource of a role binding, and what a binding is printed as
mod role_binding;
/// All commands to setup / run a runner
mod runner;
/// All secret related commands
mod secret;
/// All service account related commands
mod service_account;
/// All the commands that can be executed on a workspace.
mod workspace;

/// A list of all the commands that can be called on a workspace.
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum WorkspacedCommand {
	/// All commands that can be executed on a workspace
	#[command(flatten)]
	WorkspaceCommands(WorkspaceCommand),
	/// All deployment related commands
	#[command(flatten)]
	DeploymentCommand(DeploymentCommand),
	/// All the commands that are related to setting up a runner
	#[command(flatten)]
	RunnerCommands(RunnerCommand),
	/// All container registry related commands
	#[command(flatten)]
	ContainerRegistryCommand(ContainerRegistryCommand),
	/// All secret related commands
	#[command(flatten)]
	SecretCommand(SecretCommand),
	/// All domain related commands
	#[command(flatten)]
	DomainCommand(DomainCommand),
	/// All managed URL related commands
	#[command(flatten)]
	ManagedUrlCommand(ManagedUrlCommand),
	/// All member related commands
	#[command(flatten)]
	MemberCommand(MemberCommand),
	/// All role related commands
	#[command(flatten)]
	RoleCommand(RoleCommand),
	/// All permission related commands
	#[command(flatten)]
	PermissionCommand(PermissionCommand),
	/// All service account related commands
	#[command(flatten)]
	ServiceAccountCommand(ServiceAccountCommand),
}

/// All commands that are executed on workspace related stuff
pub async fn execute(
	command: WorkspacedCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	match command {
		WorkspacedCommand::WorkspaceCommands(commands) => {
			workspace::execute(commands, global_args, state).await
		}
		WorkspacedCommand::DeploymentCommand(command) => {
			deployment::execute(command, global_args, state).await
		}
		WorkspacedCommand::RunnerCommands(commands) => {
			runner::execute(commands, global_args, state).await
		}
		WorkspacedCommand::ContainerRegistryCommand(command) => {
			container_registry::execute(command, global_args, state).await
		}
		WorkspacedCommand::SecretCommand(command) => {
			secret::execute(command, global_args, state).await
		}
		WorkspacedCommand::DomainCommand(command) => {
			domain::execute(command, global_args, state).await
		}
		WorkspacedCommand::ManagedUrlCommand(command) => {
			managed_url::execute(command, global_args, state).await
		}
		WorkspacedCommand::MemberCommand(command) => {
			member::execute(command, global_args, state).await
		}
		WorkspacedCommand::RoleCommand(command) => role::execute(command, global_args, state).await,
		WorkspacedCommand::PermissionCommand(command) => {
			permission::execute(command, global_args, state).await
		}
		WorkspacedCommand::ServiceAccountCommand(command) => {
			service_account::execute(command, global_args, state).await
		}
	}
}
