use comfy_table::Table;
use models::api::workspace::rbac::user::*;

use super::super::role_binding::{binding_text, resource_names, role_names};
use crate::prelude::*;

/// Print info about a member of the workspace
///
/// It shows the roles the member holds, and what they hold them on.
#[derive(Command)]
#[command(form = false)]
pub struct MemberInfo {
	/// The email or user ID of the member to print info about
	#[tui(text, positional)]
	pub member: String,
}

impl Command for MemberInfo {
	type Context = WorkspaceContext;
	type Output = Output<WorkspaceMember>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if ctx.interactable() && inputs.member.get().is_none() {
			inputs
				.member
				.set(super::pick_member(ctx, true).await?.user.data.email);
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { member: given } = self;

		let member = super::list_members(ctx)
			.await?
			.into_iter()
			.find(|member| {
				member.user.email.eq_ignore_ascii_case(&given) ||
					member.user.id.to_string() == given
			})
			.ok_or_else(|| AppError::NotFound {
				kind: "member".to_string(),
				name: given,
			})?;

		let roles = role_names(ctx).await?;
		let resources = resource_names(
			ctx,
			member
				.role_bindings
				.iter()
				.map(|binding| binding.resource_id),
		)
		.await?;

		let mut table = Table::new();
		table.add_row(["User ID".to_string(), member.user.id.to_string()]);
		table.add_row([
			"Name".to_string(),
			format!("{} {}", member.user.first_name, member.user.last_name),
		]);
		table.add_row(["Email".to_string(), member.user.email.clone()]);
		table.add_row([
			"Owner".to_string(),
			match member.is_owner {
				true => "Yes, with access to everything in the workspace",
				false => "No",
			}
			.to_owned(),
		]);
		table.add_row([
			"Roles".to_string(),
			if member.role_bindings.is_empty() {
				"-".to_string()
			} else {
				member
					.role_bindings
					.iter()
					.map(|binding| binding_text(binding, &roles, &resources))
					.collect::<Vec<_>>()
					.join("\n")
			},
		]);

		Ok(Output {
			text: table.to_string(),
			json: member,
		})
	}
}
