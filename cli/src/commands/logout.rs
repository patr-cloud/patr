use crate::{prelude::*, utils::oauth};

/// Logout of your Patr account
#[derive(Command)]
#[command(form = false)]
pub struct Logout {}

impl Command for Logout {
	type Context = LocalContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut state = ctx.state.clone();

		let AuthState::LoggedIn { session, .. } = &state.auth else {
			return Ok(Output {
				text: "You are not logged in.".to_string(),
				json: ApiSuccessResponseBody::empty(),
			});
		};

		// An API token isn't ours to revoke: the user may be using it elsewhere.
		let text = if let Some(session) = session {
			oauth::revoke(&session.refresh_token).await;
			"You have been logged out."
		} else {
			"You have been logged out. Don't forget to revoke your API token!"
		};

		state.auth = AuthState::LoggedOut {};
		state.save()?;

		Ok(Output {
			text: text.to_string(),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
