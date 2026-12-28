use clap::Subcommand;
use models::api::workspace::service_account::*;

pub use self::{
	create::CreateServiceAccountArgs,
	delete::DeleteServiceAccountArgs,
	grant::GrantServiceAccountRoleArgs,
	info::ServiceAccountInfoArgs,
	list::ListServiceAccountsArgs,
	regenerate_token::RegenerateServiceAccountTokenArgs,
	revoke::RevokeServiceAccountRoleArgs,
	update::UpdateServiceAccountArgs,
};
use crate::prelude::*;

/// Create a new service account
mod create;
/// Delete a service account
mod delete;
/// Grant a service account a role
mod grant;
/// Print info about a service account
mod info;
/// List all service accounts in the workspace
mod list;
/// Replace the token of a service account
mod regenerate_token;
/// Revoke a role from a service account
mod revoke;
/// Rename a service account or change its description
mod update;

/// All service account related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ServiceAccountCommand {
	/// The commands that can be executed on service accounts
	#[command(subcommand, name = "service-account", alias = "sa")]
	ServiceAccountAction(ServiceAccountActionCommand),
	/// List all service accounts in the workspace
	#[command(name = "service-accounts")]
	ListServiceAccounts(ListServiceAccountsArgs),
}

/// The actions that can be performed on a service account
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ServiceAccountActionCommand {
	/// List all service accounts in the workspace
	#[command(alias = "ls")]
	List(ListServiceAccountsArgs),
	/// Create a new service account
	#[command(alias = "new", alias = "add")]
	Create(CreateServiceAccountArgs),
	/// Print info about a service account
	#[command(alias = "get", alias = "show")]
	Info(ServiceAccountInfoArgs),
	/// Rename a service account, change its description, or both
	#[command(alias = "edit")]
	Update(UpdateServiceAccountArgs),
	/// Replace the token of a service account
	RegenerateToken(RegenerateServiceAccountTokenArgs),
	/// Grant a service account a role
	Grant(GrantServiceAccountRoleArgs),
	/// Revoke a role from a service account
	Revoke(RevokeServiceAccountRoleArgs),
	/// Delete a service account
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteServiceAccountArgs),
}

/// Dispatch a service account subcommand to its handler.
pub async fn execute(
	command: ServiceAccountCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use ServiceAccountActionCommand::*;

	match command {
		ServiceAccountCommand::ServiceAccountAction(List(args)) |
		ServiceAccountCommand::ListServiceAccounts(args) => args.run(global_args, state).await,
		ServiceAccountCommand::ServiceAccountAction(Create(args)) => {
			args.run(global_args, state).await
		}
		ServiceAccountCommand::ServiceAccountAction(Info(args)) => {
			args.run(global_args, state).await
		}
		ServiceAccountCommand::ServiceAccountAction(Update(args)) => {
			args.run(global_args, state).await
		}
		ServiceAccountCommand::ServiceAccountAction(RegenerateToken(args)) => {
			args.run(global_args, state).await
		}
		ServiceAccountCommand::ServiceAccountAction(Grant(args)) => {
			args.run(global_args, state).await
		}
		ServiceAccountCommand::ServiceAccountAction(Revoke(args)) => {
			args.run(global_args, state).await
		}
		ServiceAccountCommand::ServiceAccountAction(Delete(args)) => {
			args.run(global_args, state).await
		}
	}
}

/// Gets a service account, with the roles it holds
async fn get_service_account(
	ctx: &WorkspaceContext,
	service_account_id: Uuid,
) -> Result<GetServiceAccountInfoResponse, AppError> {
	Ok(make_request(
		&ctx.instance,
		ApiRequest::<GetServiceAccountInfoRequest>::builder()
			.path(GetServiceAccountInfoPath {
				workspace_id: ctx.workspace_id,
				service_account_id,
			})
			.headers(GetServiceAccountInfoRequestHeaders {
				authorization: ctx.actor.token().clone(),
				user_agent: constants::USER_AGENT,
			})
			.build(),
	)
	.await?
	.body)
}

impl Searchable for ServiceAccount {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "service account";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListServiceAccountsRequest>::builder()
				.path(ListServiceAccountsPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListServiceAccountsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: ServiceAccountSearchParams {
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
				.service_accounts
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
