use std::str::FromStr;

use models::api::user::*;

use crate::{prelude::*, utils::oauth};

/// Login to your Patr account
///
/// Opens your browser to log in, unless an API token is given.
#[derive(Command)]
#[command(form = false)]
pub struct Login {
	/// The API token to log in with, instead of the browser
	#[tui(secret, env = "PATR_TOKEN")]
	pub token: Option<String>,
}

impl Command for Login {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { token } = self;

		// An API token has nothing to renew it with.
		let (token, session) = match token {
			Some(token) => (token, None),
			None => {
				let tokens = oauth::login().await?;
				(tokens.access_token, Some(tokens.session))
			}
		};

		if token.starts_with("patr_rn_") {
			return Err(AppError::ParseError(
				"That's a runner token, which can't log in. To set a runner up with it, run `patr \
				 runner setup reconnect <runner-id> -w <workspace-id> --runner-token <token>`."
					.to_string(),
			));
		}

		if token.starts_with("patr_sa_") {
			return Err(AppError::ParseError(
				"That's a service account's token, which can't log in. Pass it to the commands \
				 it's for with `--token` or `PATR_TOKEN`, along with `-w <workspace-id>`."
					.to_string(),
			));
		}

		let token = BearerToken::from_str(&token)?;

		let GetUserInfoResponse {
			basic_user_info:
				WithId {
					id: _,
					data: BasicUserInfo {
						first_name,
						last_name,
					},
				},
			email,
			..
		} = make_request(
			ApiRequest::<GetUserInfoRequest>::builder()
				.headers(GetUserInfoRequestHeaders {
					user_agent: constants::USER_AGENT,
					authorization: token.clone(),
				})
				.build(),
		)
		.await?
		.body;

		let current_workspace = make_request(
			ApiRequest::<ListUserWorkspacesRequest>::builder()
				.headers(ListUserWorkspacesRequestHeaders {
					authorization: token.clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.workspaces
		.into_iter()
		.next()
		.map(|workspace| workspace.id);

		let mut state = ctx.state.clone();
		state.auth = AuthState::LoggedIn {
			token,
			current_workspace,
			session,
		};
		state.save()?;

		Ok(Output {
			text: format!("Logged in as `{email}`. Hello {first_name} {last_name}!"),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
