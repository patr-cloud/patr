use std::sync::OnceLock;

use futures::{Stream, StreamExt};
use models::{
	ApiErrorResponse,
	ApiErrorResponseBody,
	ApiResponseBody,
	ApiSuccessResponseBody,
	AppResponse,
	prelude::*,
	utils::{False, Headers, WebSocketUpgrade},
};
use preprocess::Preprocessable;
use reqwest::Client;
use serde::{Serialize, de::DeserializeOwned};

/// A reqwest client that can be used to make requests to the API
static REQUEST_CLIENT: OnceLock<Client> = OnceLock::new();

/// Make an API request to an endpoint of `instance`.
///
/// `PATR_TEST_API_BASE_URL` is a test-only hook: the integration suite sets
/// it so that Patr Cloud is a stub server instead of a real API. Only a debug
/// build reads it, so a release binary always gets Patr Cloud's own address,
/// whatever it was built with.
pub async fn make_request<E>(
	instance: &Instance,
	ApiRequest {
		path,
		query,
		headers,
		body,
	}: ApiRequest<E>,
) -> Result<AppResponse<E>, ApiErrorResponse>
where
	E: ApiEndpoint,
	<E::RequestBody as Preprocessable>::Processed: Send,
	E::ResponseBody: DeserializeOwned + Serialize,
	E::RequestBody: DeserializeOwned + Serialize,
{
	let body = serde_json::to_value(&body)
		.map_err(|err| err.to_string())
		.map_err(|err| ApiErrorResponse {
			status_code: http::StatusCode::INTERNAL_SERVER_ERROR,
			body: ApiErrorResponseBody {
				success: False,
				error: ErrorType::server_error(err.clone()),
				message: err,
			},
		})?;
	let query = match serde_qs::to_string(&query)?.as_str() {
		// A query with no fields is serialized as `=`
		"" | "=" => String::new(),
		query => format!("?{query}"),
	};
	let base_url = match option_env!("PATR_TEST_API_BASE_URL") {
		Some(url) if cfg!(debug_assertions) && instance.is_cloud() => url.to_string(),
		_ => instance.api(),
	};
	let builder = REQUEST_CLIENT
		.get_or_init(initialize_client)
		.request(E::METHOD, format!("{}{}{}", base_url, path, query))
		.headers({
			let mut headers = headers.to_header_map();
			headers.insert(
				reqwest::header::CONTENT_TYPE,
				reqwest::header::HeaderValue::from_static("application/json"),
			);
			headers
		});

	let response = if body.is_null() {
		builder
	} else {
		builder.json(&body)
	}
	.send()
	.await;

	let response = match response {
		Ok(response) => response,
		Err(error) => {
			return Err(ApiErrorResponse {
				status_code: http::StatusCode::INTERNAL_SERVER_ERROR,
				body: ApiErrorResponseBody {
					success: False,
					error: ErrorType::server_error(error.to_string()),
					message: error.to_string(),
				},
			});
		}
	};

	let status_code = response.status();
	// Capture the raw headers before the body is consumed. The typed response
	// headers (e.g. x-total-count) are decoded only for a successful response —
	// error responses like PageOutOfBounds legitimately omit them, and decoding
	// them unconditionally would mask the real API error as "invalid headers".
	let header_map = response.headers().clone();

	match response.json::<ApiResponseBody<E::ResponseBody>>().await {
		Ok(ApiResponseBody::Success(ApiSuccessResponseBody {
			success: _,
			response: body,
		})) => {
			let Ok(headers) = E::ResponseHeaders::from_header_map(header_map) else {
				return Err(ApiErrorResponse {
					status_code: http::StatusCode::INTERNAL_SERVER_ERROR,
					body: ApiErrorResponseBody {
						success: False,
						error: ErrorType::server_error("invalid headers"),
						message: "invalid headers".to_string(),
					},
				});
			};
			Ok(AppResponse {
				status_code: http::StatusCode::from_u16(status_code.as_u16())
					.expect("Status code is not valid"),
				headers,
				body,
			})
		}
		Ok(ApiResponseBody::Error(error)) => Err(ApiErrorResponse {
			status_code: http::StatusCode::from_u16(status_code.as_u16())
				.expect("Status code is not valid"),
			body: error,
		}),
		Err(error) => {
			error!("{}", error.to_string());
			Err(ApiErrorResponse {
				status_code: http::StatusCode::INTERNAL_SERVER_ERROR,
				body: ApiErrorResponseBody {
					success: False,
					error: ErrorType::server_error(error.to_string()),
					message: error.to_string(),
				},
			})
		}
	}
}

/// Open a stream endpoint of the API of `instance`, at the address
/// [`make_request`] sends to, and hand back the messages the server sends on
/// it. The stream ends when the server closes it, and with an error when the
/// connection is lost.
pub async fn make_stream_request<E, ServerMsg, ClientMsg>(
	instance: &Instance,
	request: ApiRequest<E>,
) -> Result<
	impl Stream<Item = Result<ServerMsg, ApiErrorResponse>> + use<E, ServerMsg, ClientMsg>,
	ApiErrorResponse,
>
where
	E: ApiEndpoint<RequestBody = WebSocketUpgrade<ServerMsg, ClientMsg>>,
	<E::RequestBody as Preprocessable>::Processed: Send,
	ServerMsg: DeserializeOwned,
	ClientMsg: Serialize,
{
	let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

	let base_url = match option_env!("PATR_TEST_API_BASE_URL") {
		Some(url) if cfg!(debug_assertions) && instance.is_cloud() => url.to_string(),
		_ => instance.api(),
	};

	Ok(common::utils::client::stream_request(&base_url, request)
		.await?
		.map(|message| {
			message.map_err(|error| ApiErrorResponse {
				status_code: http::StatusCode::INTERNAL_SERVER_ERROR,
				body: ApiErrorResponseBody {
					success: False,
					error,
					message: "the connection to the stream was lost".to_string(),
				},
			})
		}))
}

/// Initialize a reqwest client that can be used across the application to make
/// requests
fn initialize_client() -> Client {
	Client::builder()
		.build()
		.expect("failed to initialize client")
}
