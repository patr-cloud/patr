use models::api::workspace::*;

use crate::prelude::*;

/// Create a new workspace
///
/// On a terminal, it asks whether to switch to the workspace once it is
/// created. Leaving that question leaves the workspace created.
#[derive(Command)]
pub struct CreateWorkspace {
	/// The name of the workspace
	#[tui(text, positional)]
	pub name: String,
	/// Switch to the workspace once it is created
	#[tui(flag)]
	pub switch: Option<bool>,
}

impl Command for CreateWorkspace {
	type Context = AuthContext;
	type Output = Output<CreateWorkspaceResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { name, switch } = self;

		let logged_in = ctx.state.server(&ctx.instance).is_some();

		if switch == Some(true) && !logged_in {
			ctx.not_logged_in()?;
		}

		let response = make_request(
			&ctx.instance,
			ApiRequest::<CreateWorkspaceRequest>::builder()
				.body(CreateWorkspaceRequest { name: name.clone() })
				.headers(CreateWorkspaceRequestHeaders {
					user_agent: constants::USER_AGENT,
					authorization: ctx.actor.token().clone(),
				})
				.build(),
		)
		.await?
		.body;

		let switch = match switch {
			Some(switch) => switch,
			None => {
				logged_in &&
					ctx.interactable() &&
					ctx.ask(
						&format!("Workspace `{name}` was created. Switch to it?"),
						true,
					)?
			}
		};

		let mut text = format!("Workspace `{name}` created with ID `{}`", response.id.id);

		let mut state = ctx.state.clone();
		if switch && let Some(server) = state.server_mut(&ctx.instance) {
			server.current_workspace = Some(response.id.id);
			state.save()?;

			text.push_str(&format!("\nSwitched to workspace `{name}`"));
		}

		Ok(Output {
			text,
			json: response,
		})
	}
}
