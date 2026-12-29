use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Delete a container registry repository
#[derive(Command)]
pub struct DeleteRepository {
	/// The repository to delete
	#[tui(search = ContainerRepository, positional)]
	pub repository: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteRepository {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
			yes,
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

		ctx.confirm(
			&format!(
				"Are you sure you want to delete {}/{}/{}?",
				ctx.instance.registry(),
				ctx.workspace_id,
				repository.name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteContainerRepositoryRequest>::builder()
				.path(DeleteContainerRepositoryPath {
					workspace_id: ctx.workspace_id,
					repository_id,
				})
				.headers(DeleteContainerRepositoryRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted repository `{}` successfully", repository.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
