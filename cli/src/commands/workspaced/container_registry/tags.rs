use comfy_table::Table;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// List tags for a container registry repository
#[derive(Command)]
pub struct ListRepositoryTags {
	/// The repository to list the tags of
	#[tui(search = ContainerRepository, positional)]
	pub repository: Uuid,
}

impl Command for ListRepositoryTags {
	type Context = WorkspaceContext;
	type Output = Output<ListContainerRepositoryTagsResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
		} = self;

		let mut tags = vec![];
		let mut start = 0;

		loop {
			let response = make_request(
				ApiRequest::<ListContainerRepositoryTagsRequest>::builder()
					.path(ListContainerRepositoryTagsPath {
						workspace_id: ctx.workspace_id,
						repository_id,
					})
					.headers(ListContainerRepositoryTagsRequestHeaders {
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

			start += response.body.tags.len();
			tags.extend(response.body.tags);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = tags
			.iter()
			.map(|tag| {
				[
					tag.tag.clone(),
					tag.digest.clone(),
					tag.last_updated.to_string(),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["Tag", "Digest", "Last Updated"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListContainerRepositoryTagsResponse { tags },
		})
	}
}
