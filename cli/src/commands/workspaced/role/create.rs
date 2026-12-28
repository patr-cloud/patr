use models::api::workspace::rbac::{Permission, role::*};

use crate::prelude::*;

/// Create a new role
///
/// On a terminal, a role that is given without its name or its permissions
/// is asked for.
#[derive(Command)]
#[command(form = false)]
pub struct CreateRole {
	/// The name of the role
	#[tui(text, positional)]
	pub name: String,
	/// What the role is for
	#[tui(text)]
	pub description: Option<String>,
	/// The permissions the role grants
	///
	/// Given once per permission, by name or ID, or once with commas between
	/// them. `patr permissions` lists them.
	#[tui(list(search = Permission), short = 'p', alias = "permissions")]
	pub permission: Vec<Uuid>,
}

impl Command for CreateRole {
	type Context = WorkspaceContext;
	type Output = Output<CreateNewRoleResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		if !ctx.interactable() || inputs.name.get().is_some() && inputs.permission.get().is_some() {
			return Ok(());
		}

		if inputs.name.get().is_none() &&
			(!crate::tui::text("Name", &mut inputs.name)? || inputs.name.get().is_none())
		{
			return Err(AppError::Aborted);
		}

		if !inputs.description.is_given() &&
			!crate::tui::text("Description (empty for none)", &mut inputs.description)?
		{
			return Err(AppError::Aborted);
		}

		if inputs.permission.get().is_none() {
			inputs
				.permission
				.set(super::pick_permissions(ctx, &[], true).await?);
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			name,
			description,
			permission: permissions,
		} = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<CreateNewRoleRequest>::builder()
				.path(CreateNewRolePath {
					workspace_id: ctx.workspace_id,
				})
				.headers(CreateNewRoleRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateNewRoleRequest {
					role: Role {
						name: name.clone(),
						description: description.unwrap_or_default(),
						is_immutable: false,
					},
					permissions: permissions.into_iter().collect(),
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: format!("Role `{name}` created with ID `{}`", response.id.id),
			json: response,
		})
	}
}
