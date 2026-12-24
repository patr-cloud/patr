use comfy_table::Table;
use models::api::workspace::rbac::user::*;

use super::super::role_binding::{binding_text, resource_names, role_names};
use crate::prelude::*;

/// List all members of the workspace
///
/// It shows the roles each member holds, and what they hold them on.
#[derive(Command)]
pub struct ListMembers {}

impl Command for ListMembers {
	type Context = WorkspaceContext;
	type Output = Output<ListUsersInWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let users = super::list_members(ctx).await?;

		let roles = role_names(ctx).await?;
		let resources = resource_names(
			ctx,
			users
				.iter()
				.flat_map(|member| &member.role_bindings)
				.map(|binding| binding.resource_id),
		)
		.await?;

		let formatted_rows = users
			.iter()
			.map(|member| {
				[
					member.user.id.to_string(),
					format!("{} {}", member.user.first_name, member.user.last_name),
					member.user.email.clone(),
					member
						.is_owner
						.then(|| "Owner".to_string())
						.into_iter()
						.chain(
							member
								.role_bindings
								.iter()
								.map(|binding| binding_text(binding, &roles, &resources)),
						)
						.collect::<Vec<_>>()
						.join("\n"),
				]
			})
			.collect::<Vec<_>>();

		Ok(Output {
			text: Table::new()
				.set_header(["User ID", "Name", "Email", "Roles"])
				.add_rows(formatted_rows)
				.to_string(),
			json: ListUsersInWorkspaceResponse { users },
		})
	}
}
