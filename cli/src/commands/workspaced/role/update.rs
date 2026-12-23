use std::collections::BTreeMap;

use models::api::workspace::rbac::{
	ListAllPermissionsPath,
	ListAllPermissionsRequest,
	ListAllPermissionsRequestHeaders,
	Permission,
	role::*,
};

use crate::prelude::*;

/// Change a role
///
/// Only what is given changes, and the rest of the role stays as it is. A
/// built-in role can't be changed.
#[derive(Command)]
#[command(submit = "Update role")]
pub struct UpdateRole {
	/// The role to update
	#[tui(search = Role, positional)]
	pub role: Uuid,
	/// The new name of the role
	#[tui(text, short = 'n')]
	pub name: Option<String>,
	/// What the role is for
	#[tui(text)]
	pub description: Patch<String>,
	/// The permissions the role grants
	///
	/// Given once per permission, by name or ID, or once with commas between
	/// them. `patr permissions` lists them.
	#[tui(list(search = Permission), short = 'p', alias = "permissions")]
	pub permission: ListPatch<Uuid>,
}

/// Gets a role as it is now, and refuses a built-in one, which can't be
/// changed
async fn get_role(ctx: &WorkspaceContext, role_id: Uuid) -> Result<GetRoleInfoResponse, AppError> {
	let response = make_request(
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

	if response.role.is_immutable {
		return Err(AppError::InvalidInput(format!(
			"`{}` is a built-in role, which can't be changed",
			response.role.name
		)));
	}

	Ok(response)
}

impl Command for UpdateRole {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactive &&
			!inputs.name.is_given() &&
			!inputs.description.is_given() &&
			!inputs.permission.is_given()
		{
			return Err(AppError::InvalidInput(
				"nothing to update: pass at least one flag, or --interactive to edit it on a form"
					.to_string(),
			));
		}

		if !ctx.interactable() {
			return Ok(());
		}

		if inputs.role.get().is_none() {
			crate::tui::search::<Role>(ctx, &(), "The role to update", &mut inputs.role, false)
				.await?;
		}

		let Some(role_id) = inputs.role.get().copied() else {
			return Ok(());
		};

		let GetRoleInfoResponse { role, permissions } = get_role(ctx, role_id).await?;

		let names = make_request(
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

		inputs.name.fill(role.data.name);
		if !role.data.description.is_empty() {
			inputs
				.description
				.fill(|description| description.fill(role.data.description));
		}
		inputs.permission.fill(
			permissions
				.into_iter()
				.map(|permission_id| {
					(
						permission_id,
						names
							.get(&permission_id)
							.cloned()
							.unwrap_or_else(|| permission_id.to_string()),
					)
				})
				.collect(),
		);

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			role: role_id,
			name,
			description,
			permission,
		} = self;

		let GetRoleInfoResponse {
			role,
			permissions: current,
		} = get_role(ctx, role_id).await?;

		let name = name.unwrap_or(role.data.name);

		make_request(
			ApiRequest::<UpdateRoleRequest>::builder()
				.path(UpdateRolePath {
					workspace_id: ctx.workspace_id,
					role_id,
				})
				.headers(UpdateRoleRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(UpdateRoleRequest {
					role: Role {
						name: name.clone(),
						description: description
							.merge(
								(!role.data.description.is_empty())
									.then_some(role.data.description),
							)
							.unwrap_or_default(),
						is_immutable: false,
					},
					permissions: permission
						.merge(current.into_iter().collect())
						.into_iter()
						.collect(),
				})
				.build(),
		)
		.await?;

		Ok(Output {
			text: format!("Updated role `{name}`"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
