use models::api::workspace::rbac::{role::Role, user::*};

use super::super::role_binding::{
	ask_binding_resource,
	binding_text,
	pick_binding,
	resolve_binding_resource,
	resource_names,
	role_names,
};
use crate::prelude::*;

/// Revoke a role from a member
///
/// The role is revoked on the whole workspace or on one resource in it, as it
/// was granted. The member stays in the workspace. On a terminal, a member
/// that is given without the role and what it is on is asked which of the
/// roles they hold to revoke.
#[derive(Command)]
#[command(form = false)]
pub struct RevokeMemberRole {
	/// The email or user ID of the member to revoke the role from
	#[tui(text, positional)]
	pub member: String,
	/// The role to revoke
	#[tui(search = Role, short = 'r')]
	pub role: Uuid,
	/// What to revoke the role on: `workspace`, or a resource as `TYPE/NAME`
	///
	/// `TYPE` is `deployment`, `runner`, `repository`, `secret`, `domain` or
	/// `managed-url`, and the resource is given by its name or ID, as in
	/// `deployment/web`. A managed URL is given by its URL or ID, as in
	/// `managed-url/app.example.com/path`. The ID of a resource on its own
	/// works too.
	#[tui(text)]
	pub on: String,
	/// Skip the confirmation
	#[tui(flag, short = 'y')]
	pub yes: Confirmation,
}

impl Command for RevokeMemberRole {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactable() {
			return Ok(());
		}

		let member = match inputs.member.get() {
			Some(given) => super::list_members(ctx)
				.await?
				.into_iter()
				.find(|member| {
					member.user.email.eq_ignore_ascii_case(given) ||
						member.user.id.to_string() == *given
				})
				.ok_or_else(|| AppError::NotFound {
					kind: "member".to_string(),
					name: given.clone(),
				})?,
			None => {
				let member = super::pick_member(ctx, false).await?;
				inputs.member.set(member.user.email.clone());

				member
			}
		};

		match (inputs.role.get().is_some(), inputs.on.get().is_some()) {
			(true, true) => {}
			(false, true) => {
				crate::tui::search::<Role>(ctx, &(), "Role", &mut inputs.role, false).await?;
			}
			(true, false) => {
				inputs
					.on
					.set(ask_binding_resource(ctx, "Revoke it on").await?);
			}
			(false, false) => {
				if member.role_bindings.is_empty() {
					return Err(AppError::InvalidInput(format!(
						"the member `{}` holds no role to revoke",
						member.user.email
					)));
				}

				let RoleBindingGrant {
					role_id,
					resource_id,
				} = pick_binding(ctx, member.role_bindings).await?;

				inputs.role.set(role_id);
				inputs.on.set(resource_id.to_string());
			}
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			member: given,
			role: role_id,
			on,
			yes,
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
		let revoked = binding_text(&binding, &roles, &resources);

		if !member.role_bindings.contains(&binding) {
			return Err(AppError::InvalidInput(format!(
				"the member `{}` doesn't hold {revoked}",
				member.user.email
			)));
		}

		ctx.confirm(
			&format!(
				"Are you sure you want to revoke {revoked} from the member `{}` in the workspace \
				 `{}`?",
				member.user.email, ctx.workspace_name
			),
			&yes,
		)?;

		// The question can sit unanswered for a while, so what the member holds
		// is read again, to send back what is there now without this binding.
		let role_bindings = super::list_members(ctx)
			.await?
			.into_iter()
			.find(|member| member.user.id == user_id)
			.ok_or_else(|| AppError::NotFound {
				kind: "member".to_string(),
				name: member.user.email.clone(),
			})?
			.role_bindings;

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
					roles: role_bindings
						.into_iter()
						.filter(|existing| *existing != binding)
						.collect(),
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Revoked {revoked} from the member `{}`", member.user.email),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
