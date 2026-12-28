use comfy_table::Table;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Print info about a container registry repository
#[derive(Command)]
pub struct RepositoryInfo {
	/// The repository to print info about
	#[tui(search = ContainerRepository, positional)]
	pub repository: Uuid,
}

impl Command for RepositoryInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetContainerRepositoryInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
		} = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
				.path(GetContainerRepositoryInfoPath {
					workspace_id: ctx.workspace_id,
					repository_id,
				})
				.headers(GetContainerRepositoryInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), repository_id.to_string()]);
		table.add_row(["Name".to_string(), response.repository.name.clone()]);
		table.add_row([
			"URL".to_string(),
			format!(
				"{}/{}/{}",
				ctx.instance.registry(),
				ctx.workspace_id,
				response.repository.name
			),
		]);
		table.add_row(["Size".to_string(), format_size(response.repository.size)]);
		table.add_row([
			"Created".to_string(),
			response.repository.created.to_string(),
		]);
		table.add_row([
			"Last Updated".to_string(),
			response.repository.last_updated.to_string(),
		]);

		Ok(Output {
			text: table.to_string(),
			json: response,
		})
	}
}
