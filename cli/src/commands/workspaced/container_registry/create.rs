use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Create a new container registry repository
#[derive(Command)]
pub struct CreateRepository {
	/// The name of the repository
	#[tui(text, positional)]
	pub name: String,
}

impl Command for CreateRepository {
	type Context = WorkspaceContext;
	type Output = Output<CreateContainerRepositoryResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { name } = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<CreateContainerRepositoryRequest>::builder()
				.path(CreateContainerRepositoryPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateContainerRepositoryRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateContainerRepositoryRequest { name: name.clone() })
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!("Repository `{name}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
