use std::{
	fmt::{self, Debug, Formatter},
	ops::Deref,
};

use time::OffsetDateTime;

use crate::{prelude::*, utils::oauth};

/// How much of an access token's hour has to be left for a command to run on
/// it, which covers the questions it asks and the default `--timeout` of a
/// wait
const RENEWAL_MARGIN_SECS: i64 = 600;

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

	async fn build(flags: Self::Flags, mut local: LocalContext) -> Result<Self, AppError> {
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
			None => {
				renew_session(&mut local.state).await?;

				let AuthState::LoggedIn { token, .. } = &local.state.auth else {
					return Err(AppError::NotLoggedIn);
				};

				token.clone()
			}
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

/// Renews the saved login's access token when it's about to expire. A refresh
/// the server rejects logs the user out, and any other failure leaves the
/// login as it is.
async fn renew_session(state: &mut AppState) -> Result<(), AppError> {
	let AuthState::LoggedIn {
		current_workspace,
		session: Some(session),
		..
	} = &state.auth
	else {
		return Ok(());
	};

	if session.token_expiry - OffsetDateTime::now_utc().unix_timestamp() >= RENEWAL_MARGIN_SECS {
		return Ok(());
	}

	state.auth = match oauth::refresh(&session.refresh_token).await {
		Ok(oauth::RefreshOutcome::Refreshed(tokens)) => AuthState::LoggedIn {
			token: tokens.access_token.parse()?,
			current_workspace: *current_workspace,
			session: Some(tokens.session),
		},
		Ok(oauth::RefreshOutcome::Rejected) => AuthState::LoggedOut {},
		Err(err) => {
			eprintln!("Couldn't renew your login: {err}");
			return Ok(());
		}
	};

	state.clone().save()
}
