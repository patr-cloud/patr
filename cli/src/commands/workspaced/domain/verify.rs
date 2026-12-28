use models::api::workspace::domain::*;

use super::verification_steps;
use crate::prelude::*;

/// Verify a domain
///
/// Checks for the DNS record that proves the domain is yours.
#[derive(Command)]
pub struct VerifyDomain {
	/// The domain to verify
	#[tui(search = WorkspaceDomain, positional)]
	pub domain: Uuid,
}

impl Command for VerifyDomain {
	type Context = WorkspaceContext;
	type Output = Output<VerifyDomainInWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { domain: domain_id } = self;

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

		let response = make_request(
			&ctx.instance,
			ApiRequest::<VerifyDomainInWorkspaceRequest>::builder()
				.path(VerifyDomainInWorkspacePath {
					workspace_id: ctx.workspace_id,
					domain_id,
				})
				.headers(VerifyDomainInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		if !response.verified {
			return Err(AppError::InvalidInput(format!(
				"Domain `{}` isn't verified yet. A new record can take a while to show \
				 up.\n\n{}",
				domain.name,
				verification_steps(domain_id, &domain.name)
			)));
		}

		Ok(Output {
			text: format!("Domain `{}` is verified", domain.name),
			json: response,
		})
	}
}
