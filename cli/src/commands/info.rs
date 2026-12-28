use comfy_table::Table;
use models::api::user::*;
use serde::Serialize;

use crate::prelude::*;

/// Get information about the current logged in user
#[derive(Command)]
#[command(form = false)]
pub struct Info {}

/// The JSON output of [`Info`]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InfoOutput {
	/// The user
	#[serde(flatten)]
	pub user: GetUserInfoResponse,
	/// The self-hosted Patr the command talked to, by the address its
	/// dashboard is opened at. It is left out for Patr Cloud.
	#[serde(rename = "serverUrl", skip_serializing_if = "Instance::is_cloud")]
	pub instance: Instance,
}

impl Command for Info {
	type Context = AuthContext;
	type Output = Output<InfoOutput>;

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
			&ctx.instance,
			ApiRequest::<GetUserInfoRequest>::builder()
				.headers(GetUserInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let mut table = Table::new();
		table
			.set_header(["Data", "Value"])
			.add_row(["ID".to_owned(), id.to_string()])
			.add_row(["First Name", first_name.as_str()])
			.add_row(["Last Name", last_name.as_str()])
			.add_row(["Email", email.as_str()])
			.add_row(["Created At", created.to_string().as_str()])
			.add_row(["2FA Enabled", is_mfa_enabled.to_string().as_str()]);
		if !ctx.instance.is_cloud() {
			table.add_row(["Server".to_owned(), ctx.instance.to_string()]);
		}

		Ok(Output {
			text: table.to_string(),
			json: InfoOutput {
				user: GetUserInfoResponse {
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
				instance: ctx.instance.clone(),
			},
		})
	}
}
