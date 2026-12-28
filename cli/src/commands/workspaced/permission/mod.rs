use clap::Subcommand;
use models::api::workspace::rbac::{
	ListAllPermissionsPath,
	ListAllPermissionsRequest,
	ListAllPermissionsRequestHeaders,
	Permission,
};

pub use self::list::ListPermissionsArgs;
use crate::prelude::*;

/// List all permissions a role can grant
mod list;

/// All permission related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum PermissionCommand {
	/// The commands that can be executed on permissions
	#[command(subcommand, name = "permission")]
	PermissionAction(PermissionActionCommand),
	/// List all permissions a role can grant
	#[command(name = "permissions")]
	ListPermissions(ListPermissionsArgs),
}

/// The actions that can be performed on a permission
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum PermissionActionCommand {
	/// List all permissions a role can grant
	#[command(alias = "ls")]
	List(ListPermissionsArgs),
}

/// Dispatch a permission subcommand to its handler.
pub async fn execute(
	command: PermissionCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use PermissionActionCommand::*;

	match command {
		PermissionCommand::PermissionAction(List(args)) |
		PermissionCommand::ListPermissions(args) => args.run(global_args, state).await,
	}
}

impl Searchable for Permission {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "permission";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let query = query.to_lowercase();

		let permissions = make_request(
			&ctx.instance,
			ApiRequest::<ListAllPermissionsRequest>::builder()
				.path(ListAllPermissionsPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListAllPermissionsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.permissions
		.into_iter()
		.filter(|permission| permission.name.to_lowercase().contains(&query))
		.map(|WithId { id, data }| (id, data))
		.collect::<Vec<_>>();

		Ok(Page {
			total: permissions.len(),
			items: if page == 0 { permissions } else { Vec::new() },
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
