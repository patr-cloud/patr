use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Delete an image (manifest) from a container registry repository
#[derive(Command)]
pub struct DeleteImage {
	/// The repository to delete the image from
	#[tui(search = ContainerRepository, short = 'r', alias = "repo")]
	pub repository: Uuid,
	/// The digest or tag of the image to delete
	#[tui(search = ContainerRepositoryManifestInfo, scope = repository, positional)]
	pub digest: String,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteImage {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
			digest: digest_or_tag,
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
				"Are you sure you want to delete the image `{}` from {}/{}/{}?",
				digest_or_tag,
				ctx.instance.registry(),
				ctx.workspace_id,
				repository.name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteContainerRepositoryManifestRequest>::builder()
				.path(DeleteContainerRepositoryManifestPath {
					workspace_id: ctx.workspace_id,
					repository_id,
					digest_or_tag: digest_or_tag.clone(),
				})
				.headers(DeleteContainerRepositoryManifestRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted image `{digest_or_tag}` successfully"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
