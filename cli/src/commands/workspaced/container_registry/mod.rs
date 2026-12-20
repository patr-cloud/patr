use clap::Subcommand;
use models::api::workspace::container_registry::*;

use self::image::ImageCommand;
use crate::prelude::*;

/// Build a Dockerfile and (optionally) push it to the Patr registry
mod build;
/// Create a new container registry repository
mod create;
/// Delete a container registry repository
mod delete;
/// Image (manifest) related commands
mod image;
/// Print info about a container registry repository
mod info;
/// List all container registry repositories
mod list;
/// Log the local docker CLI into registry.patr.cloud
mod login;
/// Tag a local image with the Patr registry URL and push it
mod push;
/// List tags for a container registry repository
mod tags;
/// Print the full registry image URL for a repository
mod url;
/// Print how much the container registry of the workspace holds
mod usage;

pub use self::{
	build::BuildImageArgs,
	create::CreateRepositoryArgs,
	delete::DeleteRepositoryArgs,
	info::RepositoryInfoArgs,
	list::ListRepositoriesArgs,
	login::RegistryLoginArgs,
	push::PushImageArgs,
	tags::ListRepositoryTagsArgs,
	url::RepositoryUrlArgs,
	usage::RegistryUsageArgs,
};

/// All container registry related commands
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ContainerRegistryCommand {
	/// The commands that can be executed on container registries
	#[command(
		subcommand,
		name = "registry",
		alias = "repo",
		alias = "container-registry",
		alias = "container-repository",
		alias = "repository"
	)]
	RegistryAction(RegistryActionCommand),
	/// List all container registry repositories in the workspace
	#[command(
		name = "registries",
		alias = "repos",
		alias = "container-registries",
		alias = "container-repositories",
		alias = "repositories"
	)]
	ListRegistries(ListRepositoriesArgs),
}

/// The actions that can be performed on container registries
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum RegistryActionCommand {
	/// Create a new container registry repository
	#[command(alias = "new", alias = "add")]
	Create(CreateRepositoryArgs),
	/// List all container registry repositories in the workspace
	#[command(alias = "ls")]
	List(ListRepositoriesArgs),
	/// List tags for a container registry repository
	Tags(ListRepositoryTagsArgs),
	/// Print info about a container registry repository
	#[command(alias = "get", alias = "show")]
	Info(RepositoryInfoArgs),
	/// Print how much the container registry of the workspace holds
	Usage(RegistryUsageArgs),
	/// Delete a container registry repository
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteRepositoryArgs),
	/// Image (manifest) related commands
	#[command(subcommand)]
	Image(ImageCommand),
	/// Print the full registry image URL for a repository
	Url(RepositoryUrlArgs),
	/// Log the local docker CLI into registry.patr.cloud using your API token
	#[command(alias = "docker-login")]
	Login(RegistryLoginArgs),
	/// Tag a local image with the Patr registry URL and push it
	Push(PushImageArgs),
	/// Build a Dockerfile and (optionally) push it to the Patr registry
	Build(BuildImageArgs),
}

/// Execute a container registry command
pub async fn execute(
	command: ContainerRegistryCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use RegistryActionCommand::*;

	match command {
		ContainerRegistryCommand::RegistryAction(Create(args)) => {
			args.run(global_args, state).await
		}
		ContainerRegistryCommand::RegistryAction(List(args)) |
		ContainerRegistryCommand::ListRegistries(args) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Tags(args)) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Info(args)) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Usage(args)) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Delete(args)) => {
			args.run(global_args, state).await
		}
		ContainerRegistryCommand::RegistryAction(Image(command)) => {
			image::execute(command, global_args, state).await
		}
		ContainerRegistryCommand::RegistryAction(Url(args)) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Login(args)) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Push(args)) => args.run(global_args, state).await,
		ContainerRegistryCommand::RegistryAction(Build(args)) => args.run(global_args, state).await,
	}
}

impl Searchable for ContainerRepository {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "repository";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: ContainerRepositorySearchParams {
						name: (!query.is_empty()).then(|| query.to_string()),
						..Default::default()
					},
					q: None,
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
				.repositories
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
