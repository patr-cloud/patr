use models::api::workspace::rbac::{role::Role, user::*};

use super::super::role_binding::{
	ask_binding_resource,
	binding_text,
	resolve_binding_resource,
	resource_names,
	role_names,
};
use crate::prelude::*;

/// Grant a member a role
///
/// The role is granted on the whole workspace or on one resource in it. A
/// member can hold a role on several resources, each granted on its own. On
/// a terminal, what isn't given is asked for.
#[derive(Command)]
#[command(form = false)]
pub struct GrantMemberRole {
	/// The email or user ID of the member to grant the role to
	#[tui(text, positional)]
	pub member: String,
	/// The role to grant
	#[tui(search = Role, short = 'r')]
	pub role: Uuid,
	/// What to grant the role on: `workspace`, or a resource as `TYPE/NAME`
	///
	/// `TYPE` is `deployment`, `runner`, `repository`, `secret`, `domain` or
	/// `managed-url`, and the resource is given by its name or ID, as in
	/// `deployment/web`. A managed URL is given by its URL or ID, as in
	/// `managed-url/app.example.com/path`. The ID of a resource on its own
	/// works too.
	#[tui(text)]
	pub on: String,
}

impl Command for GrantMemberRole {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactable() {
			return Ok(());
		}

		if inputs.member.get().is_none() {
			inputs
				.member
				.set(super::pick_member(ctx, false).await?.user.data.email);
		}

		if inputs.role.get().is_none() {
			crate::tui::search::<Role>(ctx, &(), "Role", &mut inputs.role, false).await?;
		}

		if inputs.on.get().is_none() {
			inputs
				.on
				.set(ask_binding_resource(ctx, "Grant it on").await?);
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			member: given,
			role: role_id,
			on,
		} = self;

		let binding = RoleBindingGrant {
			role_id,
			resource_id: resolve_binding_resource(ctx, &on).await?,
		};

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
		let user_id = member.user.id;

		let roles = role_names(ctx).await?;
		let resources = resource_names(ctx, [binding.resource_id]).await?;
		let granted = binding_text(&binding, &roles, &resources);

		if member.role_bindings.contains(&binding) {
			return Ok(Output {
				text: format!("The member `{}` already holds {granted}", member.user.email),
				json: ApiSuccessResponseBody::empty(),
			});
		}

		let mut role_bindings = member.role_bindings;
		role_bindings.push(binding);

		make_request(
			&ctx.instance,
			ApiRequest::<UpdateUserRolesInWorkspaceRequest>::builder()
				.path(UpdateUserRolesInWorkspacePath {
					workspace_id: ctx.workspace_id,
					user_id,
				})
				.headers(UpdateUserRolesInWorkspaceRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateUserRolesInWorkspaceRequest {
					roles: role_bindings,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Granted {granted} to the member `{}`", member.user.email),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
