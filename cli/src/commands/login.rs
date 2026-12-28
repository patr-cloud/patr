use std::str::FromStr;

use models::api::user::*;

use crate::prelude::*;

/// Login to your Patr account
///
/// `--server` logs in to a self-hosted Patr, by the address its dashboard is
/// opened at, and saves it for the commands that follow. `--server
/// app.patr.cloud` goes back to Patr Cloud.
#[derive(Command)]
pub struct Login {
	/// The API token to log in with
	#[tui(secret, env = "PATR_TOKEN")]
	pub token: String,
}

impl Command for Login {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, ctx: &Self::Context) -> Result<(), AppError> {
		ctx.check_server().await?;

		if inputs.token.get().is_some() || !ctx.interactable() {
			return Ok(());
		}

		// TODO: move this into `execute` once login is an OAuth flow. The browser
		// then opens as part of logging in, not ahead of a prompt for a token.
		let token_url = format!("{}/profile/api-tokens/new", ctx.instance.dashboard());

		eprintln!("Opening your browser to create a new API token...");
		match open::that(&token_url) {
			Ok(()) => eprintln!("Opened '{}' successfully.", token_url),
			Err(_err) => {
				eprintln!("If the browser did not open, please visit '{}'", token_url)
			}
		}

		Ok(())
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { token } = self;

		if token.starts_with("patr_rn_") {
			return Err(AppError::ParseError(format!(
				"That's a runner token, which can't log in. To set a runner up with it, run `patr \
				 runner setup reconnect <runner-id> -w <workspace-id> --runner-token <token>{}`.",
				if ctx.instance.is_cloud() {
					String::new()
				} else {
					format!(" --server {}", ctx.instance)
				}
			)));
		}

		if token.starts_with("patr_sa_") {
			return Err(AppError::ParseError(format!(
				"That's a service account's token, which can't log in. Pass it to the commands \
				 it's for with `--token` or `PATR_TOKEN`, along with `-w <workspace-id>`{}.",
				if ctx.instance.is_cloud() {
					String::new()
				} else {
					format!(" and `--server {}`", ctx.instance)
				}
			)));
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
			&ctx.instance,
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
			&ctx.instance,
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
		state.instance = ctx.instance.clone();
		state.auth = AuthState::LoggedIn {
			token,
			current_workspace,
		};
		state.save()?;

		Ok(Output {
			text: if ctx.instance.is_cloud() {
				format!("Logged in as `{email}`. Hello {first_name} {last_name}!")
			} else {
				format!(
					"Logged in to {} as `{email}`. Hello {first_name} {last_name}!",
					ctx.instance
				)
			},
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
