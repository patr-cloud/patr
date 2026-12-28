use models::api::workspace::domain::*;

use crate::prelude::*;

/// Delete a domain
#[derive(Command)]
pub struct DeleteDomain {
	/// The domain to delete
	#[tui(search = WorkspaceDomain, positional)]
	pub domain: Uuid,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteDomain {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			domain: domain_id,
			yes,
		} = self;

		let domain = make_request(
			&ctx.instance,
			ApiRequest::<GetDomainInfoInWorkspaceRequest>::builder()
				.path(GetDomainInfoInWorkspacePath {
					workspace_id: ctx.workspace_id,
					domain_id,
				})
				.headers(GetDomainInfoInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspace_domain
		.data;

		ctx.confirm(
			&format!(
				"Are you sure you want to delete the domain `{}` from the workspace `{}`?",
				domain.name, ctx.workspace_name
			),
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteDomainInWorkspaceRequest>::builder()
				.path(DeleteDomainInWorkspacePath {
					workspace_id: ctx.workspace_id,
					domain_id,
				})
				.headers(DeleteDomainInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted domain `{}` successfully", domain.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
