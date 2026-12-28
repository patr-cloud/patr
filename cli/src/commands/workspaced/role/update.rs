use models::api::workspace::rbac::{Permission, role::*};

use crate::{prelude::*, tui::Input};

/// Change a role
///
/// Only what is given changes, and the rest of the role stays as it is. A
/// built-in role can't be changed. On a terminal, a role that is given with
/// nothing to change is asked what to change.
#[derive(Command)]
#[command(form = false)]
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
		let given =
			inputs.name.is_given() || inputs.description.is_given() || inputs.permission.is_given();

		if !ctx.interactable() {
			if !given {
				return Err(AppError::InvalidInput(
					"nothing to update: pass --name, --description, --clear-description, \
					 --permission or --remove-permission"
						.to_string(),
				));
			}

			return Ok(());
		}

		if inputs.role.get().is_none() {
			crate::tui::search::<Role>(ctx, &(), "The role to update", &mut inputs.role, false)
				.await?;
		}

		let Some(role_id) = inputs.role.get().copied() else {
			return Ok(());
		};

		if given {
			return Ok(());
		}

		let GetRoleInfoResponse { role, permissions } = get_role(ctx, role_id).await?;
		let mut changed = false;

		let mut name = Input::new(Some(role.data.name.clone()));
		if !crate::tui::text("Name", &mut name)? {
			return Err(AppError::Aborted);
		}
		if let Some(name) = name.into_value() &&
			name != role.data.name
		{
			inputs.name.set(name);
			changed = true;
		}

		let mut description =
			Input::new((!role.data.description.is_empty()).then(|| role.data.description.clone()));
		if !crate::tui::text("Description (empty for none)", &mut description)? {
			return Err(AppError::Aborted);
		}
		if description.get().map(String::as_str).unwrap_or_default() != role.data.description {
			inputs.description.set(description);
			changed = true;
		}

		let current = permissions.into_iter().collect::<Vec<_>>();
		let picked = super::pick_permissions(ctx, &current, false).await?;

		let remove = current
			.iter()
			.filter(|id| !picked.iter().any(|(picked, _)| picked == *id))
			.map(|id| (*id, id.to_string()))
			.collect::<Vec<_>>();
		let add = picked
			.into_iter()
			.filter(|(id, _)| !current.contains(id))
			.collect::<Vec<_>>();

		if !add.is_empty() || !remove.is_empty() {
			inputs.permission.set(add, remove);
			changed = true;
		}

		if !changed {
			return Err(AppError::InvalidInput("nothing was changed".to_string()));
		}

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
			&ctx.instance,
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
