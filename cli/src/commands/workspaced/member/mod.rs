use clap::Subcommand;
use models::api::workspace::rbac::user::*;

pub use self::{
	grant::GrantMemberRoleArgs,
	info::MemberInfoArgs,
	list::ListMembersArgs,
	remove::RemoveMemberArgs,
	revoke::RevokeMemberRoleArgs,
};
use crate::prelude::*;

/// Grant a member a role
mod grant;
/// Print info about a member
mod info;
/// List all members of the workspace
mod list;
/// Remove a member from the workspace
mod remove;
/// Revoke a role from a member
mod revoke;

/// All member related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum MemberCommand {
	/// The commands that can be executed on members
	#[command(subcommand, name = "member")]
	MemberAction(MemberActionCommand),
	/// List all members of the workspace
	#[command(name = "members")]
	ListMembers(ListMembersArgs),
}

/// The actions that can be performed on a member
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum MemberActionCommand {
	/// List all members of the workspace
	#[command(alias = "ls")]
	List(ListMembersArgs),
	/// Print info about a member
	#[command(alias = "get", alias = "show")]
	Info(MemberInfoArgs),
	/// Grant a member a role
	Grant(GrantMemberRoleArgs),
	/// Revoke a role from a member
	Revoke(RevokeMemberRoleArgs),
	/// Remove a member from the workspace
	#[command(alias = "rm", alias = "delete")]
	Remove(RemoveMemberArgs),
}

/// Dispatch a member subcommand to its handler.
pub async fn execute(
	command: MemberCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use MemberActionCommand::*;

	match command {
		MemberCommand::MemberAction(List(args)) | MemberCommand::ListMembers(args) => {
			args.run(global_args, state).await
		}
		MemberCommand::MemberAction(Info(args)) => args.run(global_args, state).await,
		MemberCommand::MemberAction(Grant(args)) => args.run(global_args, state).await,
		MemberCommand::MemberAction(Revoke(args)) => args.run(global_args, state).await,
		MemberCommand::MemberAction(Remove(args)) => args.run(global_args, state).await,
	}
}

/// Lists every member of the workspace, with the roles each holds
async fn list_members(ctx: &WorkspaceContext) -> Result<Vec<WorkspaceMember>, AppError> {
	let mut members = vec![];
	let mut start = 0;

	loop {
		let response = make_request(
			ApiRequest::<ListUsersInWorkspaceRequest>::builder()
				.path(ListUsersInWorkspacePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListUsersInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					page: start / ListResourceQuery::DEFAULT_PAGE_SIZE,
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					search: Default::default(),
					sort: Default::default(),
					additional_query: (),
				})
				.build(),
		)
		.await?;

		start += response.body.users.len();
		members.extend(response.body.users);

		if start >= response.headers.total_count.0 {
			break;
		}
	}

	Ok(members)
}
