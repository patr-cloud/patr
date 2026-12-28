use std::{
	fmt::{self, Display, Formatter},
	ops::Deref,
};

use inquire::Select;
use models::api::{user::*, workspace::*};

use super::{Actor, AuthContext, AuthFlags};
use crate::prelude::*;

/// The flags of a command that works on a workspace
#[derive(Debug, Clone, clap::Args)]
pub struct WorkspaceFlags {
	/// The flags of a command that calls the API
	#[command(flatten)]
	pub auth: AuthFlags,
	/// The workspace to use, by ID or name, instead of the current one
	#[arg(
		short = 'w',
		long = "workspace",
		value_name = "WORKSPACE",
		env = "PATR_WORKSPACE"
	)]
	pub workspace: Option<String>,
}

/// A workspace on the list that the one to work on is picked from
struct WorkspaceChoice(WithId<Workspace>);

impl Display for WorkspaceChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0.name)
	}
}

/// The context of a command that works on a workspace
#[derive(Debug, Clone)]
pub struct WorkspaceContext {
	/// Who the command calls the API as
	pub auth: AuthContext,
	/// The workspace the command works on
	pub workspace_id: Uuid,
	/// The name of that workspace, as the API has it when the command starts
	pub workspace_name: String,
}

impl Context for WorkspaceContext {
	type Flags = WorkspaceFlags;

	async fn build(flags: Self::Flags, local: LocalContext) -> Result<Self, AppError> {
		let WorkspaceFlags {
			auth: auth_flags,
			workspace,
		} = flags;

		let explicit_token = auth_flags.token.is_some();
		let auth = AuthContext::build(auth_flags, local).await?;

		let workspace_id = match &workspace {
			Some(workspace) => workspace.parse::<Uuid>().ok(),
			None => match &auth.state.auth {
				AuthState::LoggedIn {
					current_workspace, ..
				} if !explicit_token => *current_workspace,
				_ => None,
			},
		};

		if let Some(workspace_id) = workspace_id {
			let workspace_name = make_request(
				&auth.instance,
				ApiRequest::<GetWorkspaceInfoRequest>::builder()
					.path(GetWorkspaceInfoPath { workspace_id })
					.headers(GetWorkspaceInfoRequestHeaders {
						authorization: auth.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await?
			.body
			.workspace
			.data
			.name;

			return Ok(Self {
				auth,
				workspace_id,
				workspace_name,
			});
		}

		let name = workspace;
		let is_user = matches!(auth.actor, Actor::User { .. });

		if name.is_some() && !is_user {
			return Err(AppError::InvalidInput(
				"a service account token needs the workspace's ID, not its name".to_string(),
			)
			.for_flag("--workspace"));
		}

		if name.is_none() && !(is_user && auth.interactable()) {
			return Err(AppError::MissingInput {
				flags: vec![MissingFlag {
					flag: "--workspace".to_string(),
					description: "The workspace to use, by ID or name".to_string(),
				}],
			});
		}

		let workspaces = make_request(
			&auth.instance,
			ApiRequest::<ListUserWorkspacesRequest>::builder()
				.headers(ListUserWorkspacesRequestHeaders {
					authorization: auth.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspaces;

		let workspace = match name {
			Some(name) => workspaces
				.into_iter()
				.find(|workspace| workspace.name == name)
				.ok_or(AppError::NotFound {
					kind: "workspace".to_string(),
					name,
				})?,
			None => {
				if workspaces.is_empty() {
					return Err(AppError::NoWorkspace {
						dashboard: auth.instance.dashboard(),
					});
				}

				Select::new(
					"Select a workspace",
					workspaces.into_iter().map(WorkspaceChoice).collect(),
				)
				.prompt()?
				.0
			}
		};

		Ok(Self {
			auth,
			workspace_id: workspace.id,
			workspace_name: workspace.data.name,
		})
	}
}

impl Deref for WorkspaceContext {
	type Target = AuthContext;

	fn deref(&self) -> &Self::Target {
		&self.auth
	}
}

impl AsRef<AuthContext> for WorkspaceContext {
	fn as_ref(&self) -> &AuthContext {
		&self.auth
	}
}

impl AsRef<LocalContext> for WorkspaceContext {
	fn as_ref(&self) -> &LocalContext {
		&self.auth.local
	}
}
