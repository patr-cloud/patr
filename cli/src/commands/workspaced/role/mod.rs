use std::fmt::{self, Display, Formatter};

use clap::Subcommand;
use inquire::{MultiSelect, list_option::ListOption, validator::Validation};
use models::api::workspace::rbac::{Permission, role::*};

pub use self::{
	create::CreateRoleArgs,
	delete::DeleteRoleArgs,
	info::RoleInfoArgs,
	list::ListRolesArgs,
	update::UpdateRoleArgs,
};
use crate::prelude::*;

/// Create a new role
mod create;
/// Delete a role
mod delete;
/// Print info about a role
mod info;
/// List all roles in the workspace
mod list;
/// Change a role
mod update;

/// A permission on the list that a role's permissions are picked from
struct PermissionChoice {
	/// The ID of the permission
	id: Uuid,
	/// The name of the permission, which is what it is listed as
	name: String,
}

impl Display for PermissionChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.name)
	}
}

/// Asks which permissions a role grants, on a list of every permission with
/// the `ticked` ones ticked, which typing narrows down. With `required`, at
/// least one has to be picked. It hands back each one that is picked with
/// its name.
async fn pick_permissions(
	ctx: &WorkspaceContext,
	ticked: &[Uuid],
	required: bool,
) -> Result<Vec<(Uuid, String)>, AppError> {
	let choices = Permission::page(ctx, &(), "", 0)
		.await?
		.items
		.into_iter()
		.map(|(id, permission)| PermissionChoice {
			id,
			name: permission.name,
		})
		.collect::<Vec<_>>();
	let ticked = choices
		.iter()
		.enumerate()
		.filter(|(_, choice)| ticked.contains(&choice.id))
		.map(|(index, _)| index)
		.collect::<Vec<_>>();

	let mut select = MultiSelect::new("Permissions", choices).with_default(&ticked);
	if required {
		select = select.with_validator(|picked: &[ListOption<&PermissionChoice>]| {
			Ok(if picked.is_empty() {
				Validation::Invalid("Pick at least one permission".into())
			} else {
				Validation::Valid
			})
		});
	}

	Ok(select
		.prompt()?
		.into_iter()
		.map(|PermissionChoice { id, name }| (id, name))
		.collect())
}

/// All role related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum RoleCommand {
	/// The commands that can be executed on roles
	#[command(subcommand, name = "role")]
	RoleAction(RoleActionCommand),
	/// List all roles in the workspace
	#[command(name = "roles")]
	ListRoles(ListRolesArgs),
}

/// The actions that can be performed on a role
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum RoleActionCommand {
	/// List all roles in the workspace
	#[command(alias = "ls")]
	List(ListRolesArgs),
	/// Create a new role
	#[command(alias = "new", alias = "add")]
	Create(CreateRoleArgs),
	/// Print info about a role
	#[command(alias = "get", alias = "show")]
	Info(RoleInfoArgs),
	/// Change a role
	#[command(alias = "edit")]
	Update(UpdateRoleArgs),
	/// Delete a role
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteRoleArgs),
}

/// Dispatch a role subcommand to its handler.
pub async fn execute(
	command: RoleCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use RoleActionCommand::*;

	match command {
		RoleCommand::RoleAction(List(args)) | RoleCommand::ListRoles(args) => {
			args.run(global_args, state).await
		}
		RoleCommand::RoleAction(Create(args)) => args.run(global_args, state).await,
		RoleCommand::RoleAction(Info(args)) => args.run(global_args, state).await,
		RoleCommand::RoleAction(Update(args)) => args.run(global_args, state).await,
		RoleCommand::RoleAction(Delete(args)) => args.run(global_args, state).await,
	}
}

impl Searchable for Role {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "role";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListAllRolesRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: RoleSearchParams {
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
				.roles
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
