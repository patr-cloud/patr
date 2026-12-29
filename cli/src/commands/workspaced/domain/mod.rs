use clap::Subcommand;
use models::api::workspace::domain::*;

pub use self::{
	add::AddDomainArgs,
	delete::DeleteDomainArgs,
	info::DomainInfoArgs,
	list::ListDomainsArgs,
	verify::VerifyDomainArgs,
};
use crate::prelude::*;

/// Add a domain to the workspace
mod add;
/// Delete a domain
mod delete;
/// Print info about a domain
mod info;
/// List all domains in the workspace
mod list;
/// Verify a domain
mod verify;

/// All domain related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum DomainCommand {
	/// The commands that can be executed on domains
	#[command(subcommand, name = "domain")]
	DomainAction(DomainActionCommand),
	/// List all domains in the workspace
	#[command(name = "domains")]
	ListDomains(ListDomainsArgs),
}

/// The actions that can be performed on a domain
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum DomainActionCommand {
	/// List all domains in the workspace
	#[command(alias = "ls")]
	List(ListDomainsArgs),
	/// Add a domain to the workspace
	#[command(alias = "new", alias = "create")]
	Add(AddDomainArgs),
	/// Print info about a domain
	#[command(alias = "get", alias = "show")]
	Info(DomainInfoArgs),
	/// Verify a domain
	Verify(VerifyDomainArgs),
	/// Delete a domain
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteDomainArgs),
}

/// Dispatch a domain subcommand to its handler.
pub async fn execute(
	command: DomainCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use DomainActionCommand::*;

	match command {
		DomainCommand::DomainAction(List(args)) | DomainCommand::ListDomains(args) => {
			args.run(global_args, state).await
		}
		DomainCommand::DomainAction(Add(args)) => args.run(global_args, state).await,
		DomainCommand::DomainAction(Info(args)) => args.run(global_args, state).await,
		DomainCommand::DomainAction(Verify(args)) => args.run(global_args, state).await,
		DomainCommand::DomainAction(Delete(args)) => args.run(global_args, state).await,
	}
}

/// What to tell the owner of an unverified domain to do: the DNS record that
/// verifies it, and the command that checks for it
fn verification_steps(domain_id: Uuid, name: &str) -> String {
	format!(
		concat!(
			"To verify the domain, add this record at its DNS provider:\n",
			"  Type:  TXT\n",
			"  Name:  _patr-verify.{}\n",
			"  Value: {}\n",
			"Then run `patr domain verify {}`.",
		),
		name, domain_id, name
	)
}

impl Searchable for WorkspaceDomain {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "domain";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListDomainsInWorkspaceRequest>::builder()
				.path(ListDomainsInWorkspacePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListDomainsInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: WorkspaceDomainSearchParams {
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
				.domains
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
