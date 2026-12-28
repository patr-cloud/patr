use models::api::workspace::managed_url::*;

use super::{NamedManagedUrl, get_managed_url};
use crate::prelude::*;

/// Verify the configuration of a managed URL
///
/// Checks that the DNS record of its host points at Patr.
#[derive(Command)]
pub struct VerifyManagedUrl {
	/// The managed URL to verify, by its URL or ID
	#[tui(search = NamedManagedUrl, positional)]
	pub managed_url: Uuid,
}

impl Command for VerifyManagedUrl {
	type Context = WorkspaceContext;
	type Output = Output<VerifyManagedURLConfigurationResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			managed_url: managed_url_id,
		} = self;

		let NamedManagedUrl { url, .. } = get_managed_url(ctx, managed_url_id).await?;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<VerifyManagedURLConfigurationRequest>::builder()
				.path(VerifyManagedURLConfigurationPath {
					workspace_id: ctx.workspace_id,
					managed_url_id,
				})
				.headers(VerifyManagedURLConfigurationRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		if !response.configured {
			return Err(AppError::InvalidInput(format!(
				"Managed URL `{url}` isn't configured yet. Its host needs a CNAME record that \
				 points at Patr, which the dashboard shows. A new record can take a while to \
				 show up."
			)));
		}

		Ok(Output {
			text: format!("Managed URL `{url}` is configured"),
			json: response,
		})
	}
}
