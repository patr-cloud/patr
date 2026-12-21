use comfy_table::Table;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// List images (manifests) in a container registry repository
#[derive(Command)]
pub struct ListImages {
	/// The repository to list the images of
	#[tui(search = ContainerRepository, short = 'r', alias = "repo")]
	pub repository: Uuid,
}

impl Command for ListImages {
	type Context = WorkspaceContext;
	type Output = Output<ListContainerRepositoryManifestsResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
		} = self;

		let mut manifests = vec![];
		let mut start = 0;

		loop {
			let response = make_request(
				ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
					.path(ListContainerRepositoryManifestsPath {
						workspace_id: ctx.workspace_id,
						repository_id,
					})
					.headers(ListContainerRepositoryManifestsRequestHeaders {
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

			start += response.body.manifests.len();
			manifests.extend(response.body.manifests);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = manifests
			.iter()
			.map(|manifest| {
				[
					manifest.digest.clone(),
					format_size(manifest.size),
					manifest.platform_label(),
					manifest.tags.join(", "),
					manifest.created.to_string(),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["Digest", "Size", "Platform", "Tags", "Created"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListContainerRepositoryManifestsResponse { manifests },
		})
	}
}
