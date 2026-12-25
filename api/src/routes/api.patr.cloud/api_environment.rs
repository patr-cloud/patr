use axum::http::StatusCode;
use models::api::*;

use crate::prelude::*;

pub async fn get_api_environment(
	AppRequest {
		request:
			ProcessedApiRequest {
				path: GetApiEnvironmentPath,
				query: (),
				headers: GetApiEnvironmentRequestHeaders { user_agent: _ },
				body: GetApiEnvironmentRequestProcessed,
			},
		database: _,
		redis: _,
		client_ip: _,
		state,
	}: AppRequest<'_, GetApiEnvironmentRequest>,
) -> Result<AppResponse<GetApiEnvironmentRequest>, ErrorType> {
	let deployment_type = if cfg!(feature = "cloud") {
		DeploymentType::Cloud
	} else {
		DeploymentType::SelfHosted {
			base_domain: state.config.server.base_domain.clone(),
		}
	};

	AppResponse::builder()
		.body(GetApiEnvironmentResponse {
			version: option_env!("PATR_BUILD_VERSION")
				.unwrap_or(env!("CARGO_PKG_VERSION"))
				.to_string(),
			deployment_type,
			sign_up_mode: state.config.sign_up_mode,
		})
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
