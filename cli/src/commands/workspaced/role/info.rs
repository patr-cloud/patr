use std::collections::BTreeMap;

use comfy_table::Table;
use models::api::workspace::rbac::{
	ListAllPermissionsPath,
	ListAllPermissionsRequest,
	ListAllPermissionsRequestHeaders,
	role::*,
};
use serde::Serialize;

use super::super::role_binding::{resource_names, resource_text};
use crate::prelude::*;

/// Print info about a role
///
/// It shows the permissions the role grants, and everyone who holds it.
#[derive(Command)]
pub struct RoleInfo {
	/// The role to print info about
	#[tui(search = Role, positional)]
	pub role: Uuid,
}

/// What [`RoleInfo`] prints as JSON
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleInfoOutput {
	/// The role, and the permissions it grants
	#[serde(flatten)]
	pub role: GetRoleInfoResponse,
	/// Everyone who holds the role, and what they hold it on
	pub bindings: Vec<RoleBinding>,
}

impl Command for RoleInfo {
	type Context = WorkspaceContext;
	type Output = Output<RoleInfoOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { role: role_id } = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<GetRoleInfoRequest>::builder()
				.path(GetRoleInfoPath {
					workspace_id: ctx.workspace_id,
					role_id,
				})
				.headers(GetRoleInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let permissions = make_request(
			&ctx.instance,
			ApiRequest::<ListAllPermissionsRequest>::builder()
				.path(ListAllPermissionsPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListAllPermissionsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.permissions
		.into_iter()
		.map(|WithId { id, data }| (id, data.name))
		.collect::<BTreeMap<_, _>>();

		let bindings = make_request(
			&ctx.instance,
			ApiRequest::<ListRoleBindingsRequest>::builder()
				.path(ListRoleBindingsPath {
					workspace_id: ctx.workspace_id,
					role_id,
				})
				.headers(ListRoleBindingsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.bindings;

		let resources =
			resource_names(ctx, bindings.iter().map(|binding| binding.resource_id)).await?;

		let role = &response.role;

		let mut table = Table::new();
		table.add_row(["ID".to_string(), role.id.to_string()]);
		table.add_row(["Name".to_string(), role.name.clone()]);
		if !role.description.is_empty() {
			table.add_row(["Description".to_string(), role.description.clone()]);
		}
		table.add_row([
			"Type".to_string(),
			match role.is_immutable {
				true => "Built-in, can't be changed or deleted",
				false => "Custom",
			}
			.to_owned(),
		]);
		table.add_row([
			"Permissions".to_string(),
			response
				.permissions
				.iter()
				.map(|permission_id| {
					permissions
						.get(permission_id)
						.cloned()
						.unwrap_or_else(|| format!("permission ID `{permission_id}`"))
				})
				.collect::<Vec<_>>()
				.join("\n"),
		]);
		table.add_row([
			"Held By".to_string(),
			if bindings.is_empty() {
				"-".to_string()
			} else {
				bindings
					.iter()
					.map(|binding| {
						format!(
							"{} on {}",
							match &binding.actor.data {
								WorkspaceActor::User(user) => format!("member {}", user.email),
								WorkspaceActor::ServiceAccount(service_account) => {
									format!("service account {}", service_account.name)
								}
							},
							resource_text(binding.resource_id, &resources)
						)
					})
					.collect::<Vec<_>>()
					.join("\n")
			},
		]);

		Ok(Output {
			text: table.to_string(),
			json: RoleInfoOutput {
				role: response,
				bindings,
			},
		})
	}
}
