use comfy_table::Table;
use models::api::workspace::service_account::*;

use super::super::role_binding::{binding_text, resource_names, role_names};
use crate::prelude::*;

/// Print info about a service account
///
/// It shows the roles the service account holds, and what it holds them on.
/// Its token is never shown.
#[derive(Command)]
pub struct ServiceAccountInfo {
	/// The service account to print info about
	#[tui(search = ServiceAccount, positional)]
	pub account: Uuid,
}

impl Command for ServiceAccountInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetServiceAccountInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			account: service_account_id,
		} = self;

		let response = super::get_service_account(ctx, service_account_id).await?;

		let roles = role_names(ctx).await?;
		let resources = resource_names(
			ctx,
			response
				.role_bindings
				.iter()
				.map(|binding| binding.resource_id),
		)
		.await?;

		let service_account = &response.service_account;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), service_account.id.to_string()]);
		table.add_row(["Name".to_string(), service_account.name.clone()]);
		if let Some(description) = &service_account.description {
			table.add_row(["Description".to_string(), description.clone()]);
		}
		table.add_row([
			"Roles".to_string(),
			if response.role_bindings.is_empty() {
				"-".to_string()
			} else {
				response
					.role_bindings
					.iter()
					.map(|binding| binding_text(binding, &roles, &resources))
					.collect::<Vec<_>>()
					.join("\n")
			},
		]);

		Ok(Output {
			text: table.to_string(),
			json: response,
		})
	}
}
