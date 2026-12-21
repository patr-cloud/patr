use models::api::workspace::rbac::{Permission, role::*};

use crate::prelude::*;

/// Create a new role
#[derive(Command)]
#[command(submit = "Create role")]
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

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			name,
			description,
			permission: permissions,
		} = self;

		let response = make_request(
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
