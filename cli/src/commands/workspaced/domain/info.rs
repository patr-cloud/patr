use comfy_table::Table;
use models::api::workspace::domain::*;

use super::verification_steps;
use crate::prelude::*;

/// Print info about a domain
#[derive(Command)]
pub struct DomainInfo {
	/// The domain to print info about
	#[tui(search = WorkspaceDomain, positional)]
	pub domain: Uuid,
}

impl Command for DomainInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetDomainInfoInWorkspaceResponse>;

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
		.workspace_domain;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), domain.id.to_string()]);
		table.add_row(["Name".to_string(), domain.data.name.clone()]);
		table.add_row([
			"Verified".to_string(),
			match domain.data.is_verified {
				true => "✅ Verified",
				false => "❌ Unverified",
			}
			.to_string(),
		]);
		table.add_row([
			"Last Verified".to_string(),
			domain
				.data
				.last_verified
				.map(|last_verified| last_verified.to_string())
				.unwrap_or_else(|| "-".to_string()),
		]);

		let mut text = table.to_string();

		if !domain.data.is_verified {
			text.push_str("\n\n");
			text.push_str(&verification_steps(domain.id, &domain.data.name));
		}

		Ok(Output {
			text,
			json: GetDomainInfoInWorkspaceResponse {
				workspace_domain: domain,
			},
		})
	}
}
