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

		let tags = every_page(async |page| {
			let response = make_request(
				&ctx.instance,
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
						page,
						count: ListResourceQuery::DEFAULT_PAGE_SIZE,
						search: Default::default(),
						sort: Default::default(),
						additional_query: (),
					})
					.build(),
			)
			.await?;

			Ok((response.body.tags, response.headers.total_count.0))
		})
		.await?;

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
