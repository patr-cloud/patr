use axum::http::StatusCode;
use models::api::auth::*;

use crate::{models::permissions, prelude::*};

/// Log the user out by deleting the login the request came from, which ends
/// that session. To end another one, see `DeleteWebLogin`.
pub async fn logout(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: LogoutPath,
				query: (),
				headers: LogoutRequestHeaders {
					authorization: _,
					user_agent: _,
				},
				body: LogoutRequestProcessed,
			},
		database,
		redis,
		client_ip: _,
		actor_data,
		state: _,
	}: AuthenticatedAppRequest<'_, LogoutRequest>,
) -> Result<AppResponse<LogoutRequest>, ErrorType> {
	info!("Logging out user: {}", actor_data.id);

	query!(
		r#"
		DELETE FROM
			web_login
		WHERE
			login_id = $1;
		"#,
		actor_data.login_id,
	)
	.execute(&mut **database)
	.await?;

	trace!("Deleted web login");

	query!(
		r#"
		DELETE FROM
			user_login
		WHERE
			login_id = $1;
		"#,
		actor_data.login_id,
	)
	.execute(&mut **database)
	.await?;

	trace!("Deleted user login");

	permissions::mark_login_stale(redis, &actor_data.login_id).await?;

	AppResponse::builder()
		.body(LogoutResponse)
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
