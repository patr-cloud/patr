use crate::prelude::*;

/// Logout of your Patr account
///
/// It logs out of the server the command talks to, and leaves the logins of
/// the others as they are.
#[derive(Command)]
#[command(form = false)]
pub struct Logout {}

impl Command for Logout {
	type Context = ServerContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let ServerContext { instance, .. } = ctx;
		let mut state = ctx.state.clone();

		if state.server(instance).is_none() {
			return Ok(Output {
				text: if instance.is_cloud() {
					"You are not logged in.".to_string()
				} else {
					format!("You are not logged in to {instance}.")
				},
				json: ApiSuccessResponseBody::empty(),
			});
		}

		state.servers.retain(|server| server.instance != *instance);
		state.save()?;

		Ok(Output {
			text: if instance.is_cloud() {
				"You have been logged out. Don't forget to revoke your API token!".to_string()
			} else {
				format!(
					"You have been logged out of {instance}. Don't forget to revoke your API \
					 token!"
				)
			},
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
