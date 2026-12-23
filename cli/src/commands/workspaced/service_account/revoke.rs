use models::api::workspace::{
	rbac::{role::Role, user::RoleBindingGrant},
	service_account::*,
};

use super::super::role_binding::{
	binding_text,
	resolve_binding_resource,
	resource_names,
	role_names,
};
use crate::prelude::*;

/// Revoke a role from a service account
///
/// The role is revoked on the whole workspace or on one resource in it, as it
/// was granted.
#[derive(Command)]
pub struct RevokeServiceAccountRole {
	/// The service account to revoke the role from
	#[tui(search = ServiceAccount, positional)]
	pub account: Uuid,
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

impl Command for RevokeServiceAccountRole {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			account: service_account_id,
			role: role_id,
			on,
			yes,
		} = self;

		let binding = RoleBindingGrant {
			role_id,
			resource_id: resolve_binding_resource(ctx, &on).await?,
		};

		let GetServiceAccountInfoResponse {
			service_account: WithId {
				data: service_account,
				..
			},
			role_bindings,
		} = super::get_service_account(ctx, service_account_id).await?;
		let name = service_account.name.clone();

		let roles = role_names(ctx).await?;
		let resources = resource_names(ctx, [binding.resource_id]).await?;
		let revoked = binding_text(&binding, &roles, &resources);

		if !role_bindings.contains(&binding) {
			return Err(AppError::InvalidInput(format!(
				"the service account `{name}` doesn't hold {revoked}"
			)));
		}

		ctx.confirm(
			&format!(
				"Are you sure you want to revoke {revoked} from the service account `{name}` in \
				 the workspace `{}`?",
				ctx.workspace_name
			),
			&yes,
		)?;

		// The question can sit unanswered for a while, so the service account is
		// read again, to send back what it holds now without this binding.
		let GetServiceAccountInfoResponse {
			service_account: WithId {
				data: service_account,
				..
			},
			role_bindings,
		} = super::get_service_account(ctx, service_account_id).await?;

		make_request(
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
					role_bindings: role_bindings
						.into_iter()
						.filter(|existing| *existing != binding)
						.collect(),
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Revoked {revoked} from the service account `{name}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
