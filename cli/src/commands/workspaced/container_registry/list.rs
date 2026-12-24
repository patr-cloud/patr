use comfy_table::Table;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// List all container registry repositories in the workspace
#[derive(Command)]
pub struct ListRepositories {}

impl Command for ListRepositories {
	type Context = WorkspaceContext;
	type Output = Output<ListContainerRepositoriesResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut repositories = vec![];
		let mut start = 0;

		loop {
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
						page: start / ListResourceQuery::DEFAULT_PAGE_SIZE,
						count: ListResourceQuery::DEFAULT_PAGE_SIZE,
						search: Default::default(),
						sort: Default::default(),
						additional_query: (),
					})
					.build(),
			)
			.await?;

			start += response.body.repositories.len();
			repositories.extend(response.body.repositories);

			if start >= response.headers.total_count.0 {
				break;
			}
		}

		let formatted_rows = repositories
			.iter()
			.map(|repo| {
				[
					repo.id.to_string(),
					repo.name.clone(),
					format_size(repo.size),
					repo.last_updated.to_string(),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["ID", "Name", "Size", "Last Updated"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListContainerRepositoriesResponse { repositories },
		})
	}
}

/// Format a byte count as a human-readable string (GiB / MiB / KiB / B).
fn format_size(bytes: u64) -> String {
	const KIB: u64 = 1024;
	const MIB: u64 = KIB * 1024;
	const GIB: u64 = MIB * 1024;

	if bytes >= GIB {
		format!("{:.2} GiB", bytes as f64 / GIB as f64)
	} else if bytes >= MIB {
		format!("{:.2} MiB", bytes as f64 / MIB as f64)
	} else if bytes >= KIB {
		format!("{:.2} KiB", bytes as f64 / KIB as f64)
	} else {
		format!("{} B", bytes)
	}
}
