use models::{ApiSuccessResponseBody, api::*};

use crate::prelude::*;

#[tokio::test]
async fn get_api_environment_reports_cloud() {
	let setup = setup().await.expect("failed to setup test server");

	// `/info` is unauthenticated — no token needed.
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetApiEnvironmentRequest>::builder()
				.headers(GetApiEnvironmentRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetApiEnvironmentResponse>>();

	assert!(
		!response.response.version.is_empty(),
		"version should be reported"
	);
	assert_eq!(
		response.response.deployment_type,
		DeploymentType::Cloud,
		"the test suite builds with the cloud feature"
	);
}

#[tokio::test]
async fn get_api_environment_reports_sign_up_mode() {
	let mut setup = setup().await.expect("failed to setup test server");

	for sign_up_mode in [SignUpMode::Open, SignUpMode::InviteOnly] {
		setup.set_sign_up_mode(sign_up_mode).await;

		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<GetApiEnvironmentRequest>::builder()
					.headers(GetApiEnvironmentRequestHeaders {
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await
			.json::<ApiSuccessResponseBody<GetApiEnvironmentResponse>>();

		assert_eq!(
			response.response.sign_up_mode, sign_up_mode,
			"the configured mode should be reported"
		);
	}
}
