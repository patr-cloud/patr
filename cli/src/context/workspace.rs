use std::ops::Deref;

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

/// The context of a command that works on a workspace
#[derive(Debug, Clone)]
pub struct WorkspaceContext {
	/// Who the command calls the API as
	pub auth: AuthContext,
	/// The workspace the command works on
	pub workspace_id: Uuid,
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

		let name = match workspace {
			Some(workspace) => match workspace.parse::<Uuid>() {
				Ok(workspace_id) => {
					make_request(
						ApiRequest::<GetWorkspaceInfoRequest>::builder()
							.path(GetWorkspaceInfoPath { workspace_id })
							.headers(GetWorkspaceInfoRequestHeaders {
								authorization: auth.actor.token().clone(),
								user_agent: constants::USER_AGENT,
							})
							.build(),
					)
					.await?;

					return Ok(Self { auth, workspace_id });
				}
				Err(_) => Some(workspace),
			},
			None => {
				if let AuthState::LoggedIn {
					current_workspace: Some(workspace_id),
					..
				} = &auth.state.auth &&
					!explicit_token
				{
					let workspace_id = *workspace_id;

					return Ok(Self { auth, workspace_id });
				}

				None
			}
		};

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

		let workspace_id = match name {
			Some(name) => {
				workspaces
					.into_iter()
					.find(|workspace| workspace.name == name)
					.ok_or(AppError::NotFound {
						kind: "workspace".to_string(),
						name,
					})?
					.id
			}
			None => {
				if workspaces.is_empty() {
					return Err(AppError::NoWorkspace);
				}

				let index = Select::new(
					"Select a workspace",
					workspaces
						.iter()
						.map(|workspace| workspace.name.clone())
						.collect(),
				)
				.raw_prompt()?
				.index;

				workspaces[index].id
			}
		};

		Ok(Self { auth, workspace_id })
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
