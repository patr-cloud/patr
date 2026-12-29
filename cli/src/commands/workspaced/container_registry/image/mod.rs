use clap::Subcommand;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Delete an image (manifest) from a container registry repository
mod delete;
/// Print info about an image (manifest) in a container registry repository
mod info;
/// List images (manifests) in a container registry repository
mod list;

pub use self::{delete::DeleteImageArgs, info::ImageInfoArgs, list::ListImagesArgs};

/// Image (manifest) related commands for a container registry repository
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum ImageCommand {
	/// List images (manifests) in a repository
	#[command(alias = "ls")]
	List(ListImagesArgs),
	/// Print info about an image (manifest) in a repository
	#[command(alias = "get", alias = "show")]
	Info(ImageInfoArgs),
	/// Delete an image (manifest) from a repository
	#[command(alias = "remove", alias = "rm")]
	Delete(DeleteImageArgs),
}

/// Execute an image command
pub async fn execute(
	command: ImageCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	match command {
		ImageCommand::List(args) => args.run(global_args, state).await,
		ImageCommand::Info(args) => args.run(global_args, state).await,
		ImageCommand::Delete(args) => args.run(global_args, state).await,
	}
}

impl Searchable for ContainerRepositoryManifestInfo {
	type Context = WorkspaceContext;
	type Id = String;
	type Scope = Uuid;

	const KIND: &'static str = "image";

	async fn page(
		ctx: &Self::Context,
		scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			&ctx.instance,
			ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
				.path(ListContainerRepositoryManifestsPath {
					workspace_id: ctx.workspace_id,
					repository_id: *scope,
				})
				.headers(ListContainerRepositoryManifestsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: ContainerRepositoryManifestInfoSearchParams {
						digest: (!query.is_empty()).then(|| query.to_string()),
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
				.manifests
				.into_iter()
				.map(|manifest| (manifest.digest.clone(), manifest))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.digest
	}

	fn label(&self) -> String {
		if self.tags.is_empty() {
			format!("{} ({})", self.digest, self.platform_label())
		} else {
			format!(
				"{} [{}] ({})",
				self.digest,
				self.tags.join(", "),
				self.platform_label()
			)
		}
	}
}
