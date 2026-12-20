use comfy_table::Table;
use models::api::user::*;

use crate::prelude::*;

/// Get information about the current logged in user
#[derive(Command)]
#[command(form = false)]
pub struct Info {}

impl Command for Info {
	type Context = AuthContext;
	type Output = Output<GetUserInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let GetUserInfoResponse {
			basic_user_info:
				WithId {
					id,
					data: BasicUserInfo {
						first_name,
						last_name,
					},
				},
			created,
			email,
			is_mfa_enabled,
		} = make_request(
			ApiRequest::<GetUserInfoRequest>::builder()
				.headers(GetUserInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		Ok(Output {
			text: Table::new()
				.set_header(["Data", "Value"])
				.add_row(["ID".to_owned(), id.to_string()])
				.add_row(["First Name", first_name.as_str()])
				.add_row(["Last Name", last_name.as_str()])
				.add_row(["Email", email.as_str()])
				.add_row(["Created At", created.to_string().as_str()])
				.add_row(["2FA Enabled", is_mfa_enabled.to_string().as_str()])
				.to_string(),
			json: GetUserInfoResponse {
				basic_user_info: WithId {
					id,
					data: BasicUserInfo {
						first_name,
						last_name,
					},
				},
				created,
				email,
				is_mfa_enabled,
			},
		})
	}
}
