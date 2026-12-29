use models::api::workspace::{
	rbac::{role::Role, user::RoleBindingGrant},
	service_account::*,
};

use super::super::role_binding::{
	ask_binding_resource,
	binding_text,
	resolve_binding_resource,
	resource_names,
	role_names,
};
use crate::prelude::*;

/// Grant a service account a role
///
/// The role is granted on the whole workspace or on one resource in it. A
/// service account can hold a role on several resources, each granted on its
/// own. On a terminal, what isn't given is asked for.
#[derive(Command)]
#[command(form = false)]
pub struct GrantServiceAccountRole {
	/// The service account to grant the role to
	#[tui(search = ServiceAccount, positional)]
	pub account: Uuid,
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

impl Command for GrantServiceAccountRole {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactable() {
			return Ok(());
		}

		if inputs.account.get().is_none() {
			crate::tui::search::<ServiceAccount>(
				ctx,
				&(),
				"Service account",
				&mut inputs.account,
				false,
			)
			.await?;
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
			account: service_account_id,
			role: role_id,
			on,
		} = self;

		let binding = RoleBindingGrant {
			role_id,
			resource_id: resolve_binding_resource(ctx, &on).await?,
		};

		let GetServiceAccountInfoResponse {
			service_account,
			mut role_bindings,
		} = super::get_service_account(ctx, service_account_id).await?;

		let roles = role_names(ctx).await?;
		let resources = resource_names(ctx, [binding.resource_id]).await?;
		let granted = binding_text(&binding, &roles, &resources);

		if role_bindings.contains(&binding) {
			return Ok(Output {
				text: format!(
					"The service account `{}` already holds {granted}",
					service_account.name
				),
				json: ApiSuccessResponseBody::empty(),
			});
		}

		role_bindings.push(binding);

		let WithId {
			data: service_account,
			..
		} = service_account;
		let name = service_account.name.clone();

		make_request(
			&ctx.instance,
			ApiRequest::<UpdateServiceAccountRequest>::builder()
				.path(UpdateServiceAccountPath {
					workspace_id: ctx.workspace_id,
					service_account_id,
				})
				.headers(UpdateServiceAccountRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateServiceAccountRequest {
					service_account,
					role_bindings,
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Granted {granted} to the service account `{name}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
