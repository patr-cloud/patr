use std::{
	fmt::{self, Debug, Formatter},
	ops::Deref,
};

use crate::prelude::*;

/// The flags of a command that calls the API
#[derive(Clone, clap::Args)]
pub struct AuthFlags {
	/// The token to authenticate with, instead of the saved login
	#[arg(long = "token", env = "PATR_TOKEN", hide_env_values = true)]
	pub token: Option<String>,
}

impl Debug for AuthFlags {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.debug_struct("AuthFlags")
			.field("token", &self.token.as_ref().map(|_| "***"))
			.finish()
	}
}

/// Who a command calls the API as
#[derive(Debug, Clone)]
pub enum Actor {
	/// A user, with a login or an API token
	User {
		/// The user's token
		token: BearerToken,
	},
	/// A service account
	ServiceAccount {
		/// The service account's token
		token: BearerToken,
	},
}

impl Actor {
	/// Works out who a token belongs to from its prefix
	fn new(token: BearerToken) -> Self {
		if token.0.token().starts_with("patr_sa_") {
			Self::ServiceAccount { token }
		} else {
			Self::User { token }
		}
	}

	/// The token to call the API with
	pub fn token(&self) -> &BearerToken {
		match self {
			Self::User { token } | Self::ServiceAccount { token } => token,
		}
	}
}

/// The context of a command that calls the API
#[derive(Debug, Clone)]
pub struct AuthContext {
	/// The part every context has
	pub local: LocalContext,
	/// Who the command calls the API as
	pub actor: Actor,
}

impl Context for AuthContext {
	type Flags = AuthFlags;

	async fn build(flags: Self::Flags, local: LocalContext) -> Result<Self, AppError> {
		let AuthFlags { token } = flags;

		let token = match token {
			Some(token) => {
				if token.is_empty() {
					return Err(AppError::InvalidInput("the token is empty".to_string())
						.for_flag("--token"));
				}

				token.parse::<BearerToken>().map_err(|_| {
					AppError::InvalidInput("that isn't a valid token".to_string())
						.for_flag("--token")
				})?
			}
			None => match &local.state.auth {
				AuthState::LoggedIn { token, .. } if local.is_logged_in() => token.clone(),
				_ => return Err(local.not_logged_in()),
			},
		};

		Ok(Self {
			local,
			actor: Actor::new(token),
		})
	}
}

impl Deref for AuthContext {
	type Target = LocalContext;

	fn deref(&self) -> &Self::Target {
		&self.local
	}
}

impl AsRef<LocalContext> for AuthContext {
	fn as_ref(&self) -> &LocalContext {
		&self.local
	}
}
