use models::api::workspace::container_registry::*;
use serde::Serialize;

use crate::prelude::*;

/// Print the full registry image URL for a repository
#[derive(Command)]
pub struct RepositoryUrl {
	/// The repository to print the URL of
	#[tui(search = ContainerRepository, positional)]
	pub repository: Uuid,
}

/// The JSON output of [`RepositoryUrl`]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepositoryUrlOutput {
	/// The URL images of the repository are pushed to and pulled from
	pub url: String,
}

impl Command for RepositoryUrl {
	type Context = WorkspaceContext;
	type Output = Output<RepositoryUrlOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
		} = self;

		let repository = make_request(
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
		.body
		.repository;

		let url = format!(
			"{}/{}/{}",
			ctx.instance.registry(),
			ctx.workspace_id,
			repository.name
		);

		Ok(Output {
			text: url.clone(),
			json: RepositoryUrlOutput { url },
		})
	}
}
