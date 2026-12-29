use clap::Subcommand;
use models::api::workspace::secret::*;

pub use self::{
	create::CreateSecretArgs,
	delete::DeleteSecretArgs,
	info::SecretInfoArgs,
	list::ListSecretsArgs,
	update::UpdateSecretArgs,
};
use crate::prelude::*;

/// Create a new secret
mod create;
/// Delete a secret
mod delete;
/// Print info about a secret
mod info;
/// List all secrets in the workspace
mod list;
/// Rename a secret or change its value
mod update;

/// All secret related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum SecretCommand {
	/// The commands that can be executed on secrets
	#[command(subcommand, name = "secret")]
	SecretAction(SecretActionCommand),
	/// List all secrets in the workspace
	#[command(name = "secrets")]
	ListSecrets(ListSecretsArgs),
}

/// The actions that can be performed on a secret
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum SecretActionCommand {
	/// List all secrets in the workspace
	#[command(alias = "ls")]
	List(ListSecretsArgs),
	/// Create a new secret
	#[command(alias = "new", alias = "add")]
	Create(CreateSecretArgs),
	/// Print info about a secret
	#[command(alias = "get", alias = "show")]
	Info(SecretInfoArgs),
	/// Rename a secret, change its value, or both
	#[command(alias = "edit")]
	Update(UpdateSecretArgs),
	/// Delete a secret
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteSecretArgs),
}

/// Dispatch a secret subcommand to its handler.
pub async fn execute(
	command: SecretCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use SecretActionCommand::*;

	match command {
		SecretCommand::SecretAction(List(args)) | SecretCommand::ListSecrets(args) => {
			args.run(global_args, state).await
		}
		SecretCommand::SecretAction(Create(args)) => args.run(global_args, state).await,
		SecretCommand::SecretAction(Info(args)) => args.run(global_args, state).await,
		SecretCommand::SecretAction(Update(args)) => args.run(global_args, state).await,
		SecretCommand::SecretAction(Delete(args)) => args.run(global_args, state).await,
	}
}

impl Searchable for Secret {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "secret";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListSecretsForWorkspaceRequest>::builder()
				.path(ListSecretsForWorkspacePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListSecretsForWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: SecretSearchParams {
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
				.secrets
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
