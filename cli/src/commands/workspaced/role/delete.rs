use models::api::workspace::rbac::role::*;

use crate::prelude::*;

/// Delete a role
///
/// A built-in role can't be deleted.
#[derive(Command)]
pub struct DeleteRole {
	/// The role to delete
	#[tui(search = Role, positional)]
	pub role: Uuid,
	/// Take the role away from everyone who holds it
	///
	/// Without it, a role that a member or a service account holds isn't
	/// deleted.
	#[tui(flag)]
	pub remove_bindings: bool,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for DeleteRole {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			role: role_id,
			remove_bindings,
			yes,
		} = self;

		let role = make_request(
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
		.body
		.role
		.data;

		ctx.confirm(
			&if remove_bindings {
				format!(
					"Are you sure you want to delete the role `{}` from the workspace `{}`, and \
					 take it away from everyone who holds it?",
					role.name, ctx.workspace_name
				)
			} else {
				format!(
					"Are you sure you want to delete the role `{}` from the workspace `{}`?",
					role.name, ctx.workspace_name
				)
			},
			&yes,
		)?;

		make_request(
			&ctx.instance,
			ApiRequest::<DeleteRoleRequest>::builder()
				.path(DeleteRolePath {
					workspace_id: ctx.workspace_id,
					role_id,
				})
				.query(DeleteRoleQuery { remove_bindings })
				.headers(DeleteRoleRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Deleted role `{}` successfully", role.name),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
