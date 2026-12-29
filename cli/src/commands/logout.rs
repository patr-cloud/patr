use crate::prelude::*;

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

		if state.is_logged_out() && state.instance.is_cloud() {
			return Ok(Output {
				text: "You are not logged in.".to_string(),
				json: ApiSuccessResponseBody::empty(),
			});
		}

		state.instance = Instance::Cloud;
		state.auth = AuthState::LoggedOut {};
		state.save()?;

		Ok(Output {
			text: if ctx.state.instance.is_cloud() {
				"You have been logged out. Don't forget to revoke your API token!".to_string()
			} else {
				format!(
					"You have been logged out of {}. Don't forget to revoke your API token!",
					ctx.state.instance
				)
			},
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
