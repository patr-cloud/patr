use std::{fmt::Debug, io::Error as IoError, str::FromStr, sync::OnceLock, time::Duration};

use futures::{Sink, SinkExt, Stream, StreamExt};
use http::{StatusCode, Uri};
use models::{
	ApiErrorResponse,
	ApiErrorResponseBody,
	ApiResponseBody,
	utils::{False, Headers, WebSocketUpgrade},
};
use preprocess::Preprocessable;
use reqwest::Client;
use serde::{Serialize, de::DeserializeOwned};
use tokio_tungstenite::tungstenite::{
	Error as TungsteniteError,
	Message,
	client::IntoClientRequest,
};

use crate::prelude::*;

/// A reqwest client that can be used to make requests to the API
#[doc(hidden)]
static REQUEST_CLIENT: OnceLock<Client> = OnceLock::new();

/// Make an API request to an endpoint of the API at `base_url`.
#[instrument(skip_all, fields(route = format!("{} {}", E::METHOD, path)))]
pub async fn make_request<E>(
	base_url: &str,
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
	let builder = REQUEST_CLIENT
		.get_or_init(initialize_client)
		.request(E::METHOD, format!("{}{}{}", base_url, path, query))
		.headers(
			headers
				.to_header_map()
				.into_iter()
				.filter_map(|(key, value)| {
					Some((
						reqwest::header::HeaderName::from_str(key?.as_str()).unwrap(),
						reqwest::header::HeaderValue::from_str(value.to_str().unwrap()).unwrap(),
					))
				})
				.chain([(
					reqwest::header::CONTENT_TYPE,
					reqwest::header::HeaderValue::from_static("application/json"),
				)])
				.collect(),
		);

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
	let header_map = response
		.headers()
		.into_iter()
		.map(|(key, value)| {
			(
				http::HeaderName::from_str(key.as_str()).unwrap(),
				http::header::HeaderValue::from_str(value.to_str().unwrap()).unwrap(),
			)
		})
		.collect();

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
				status_code: http::StatusCode::from_u16(status_code.as_u16()).unwrap(),
				headers,
				body,
			})
		}
		Ok(ApiResponseBody::Error(error)) => Err(ApiErrorResponse {
			status_code: http::StatusCode::from_u16(status_code.as_u16()).unwrap(),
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

/// Send a streaming request to the API at `base_url` to listen for messages.
/// A path in `base_url`, as a self-hosted instance's API has, goes before the
/// endpoint's.
#[instrument(skip(request), fields(route = format!("{} {}", E::METHOD, request.path)))]
pub async fn stream_request<E, ServerMsg, ClientMsg>(
	base_url: &str,
	request: ApiRequest<E>,
) -> Result<
	impl Stream<Item = Result<ServerMsg, ErrorType>>
	+ Sink<ClientMsg, Error: Debug>
	+ use<E, ServerMsg, ClientMsg>,
	ApiErrorResponse,
>
where
	E: ApiEndpoint<RequestBody = WebSocketUpgrade<ServerMsg, ClientMsg>>,
	<E::RequestBody as Preprocessable>::Processed: Send,
	ServerMsg: DeserializeOwned,
	ClientMsg: Serialize,
{
	let query = match serde_qs::to_string(&request.query)
		.map_err(|err| ApiErrorResponse {
			status_code: StatusCode::INTERNAL_SERVER_ERROR,
			body: ApiErrorResponseBody {
				success: False,
				error: ErrorType::server_error(&err),
				message: err.to_string(),
			},
		})?
		.as_str()
	{
		// A query with no fields is serialized as `=`
		"" | "=" => String::new(),
		query => format!("?{query}"),
	};
	let address = base_url
		.trim_start_matches("https://")
		.trim_start_matches("http://");
	let (authority, base_path) = address
		.find('/')
		.map_or((address, ""), |index| address.split_at(index));
	let mut client_request = Uri::builder()
		.scheme(
			if base_url.starts_with("https") {
				"wss"
			} else {
				"ws"
			},
		)
		.authority(authority)
		.path_and_query(format!("{}{}{}", base_path, request.path, query))
		.build()
		.map_err(|err| ApiErrorResponse {
			status_code: StatusCode::INTERNAL_SERVER_ERROR,
			body: ApiErrorResponseBody {
				success: False,
				error: ErrorType::server_error(&err),
				message: err.to_string(),
			},
		})?
		.into_client_request()
		.map_err(|err| ApiErrorResponse {
			status_code: StatusCode::INTERNAL_SERVER_ERROR,
			body: ApiErrorResponseBody {
				success: False,
				error: ErrorType::server_error(&err),
				message: err.to_string(),
			},
		})?;
	for (header, value) in &request.headers.to_header_map() {
		client_request
			.headers_mut()
			.insert(header.clone(), value.clone());
	}
	*client_request.method_mut() = E::METHOD;

	let stream = tokio_tungstenite::connect_async(client_request)
		.await
		.map_err(|err| match err {
			TungsteniteError::Http(err) => {
				let (parts, body) = err.into_parts();
				let body = body.unwrap_or_default();
				ApiErrorResponse {
					status_code: parts.status,
					body: serde_json::from_slice(&body).unwrap_or_else(|err| {
						error!("Failed to parse error body: {}", err);
						ApiErrorResponseBody {
							success: False,
							error: ErrorType::server_error(&err),
							message: err.to_string(),
						}
					}),
				}
			}
			err => ApiErrorResponse {
				status_code: StatusCode::INTERNAL_SERVER_ERROR,
				body: ApiErrorResponseBody {
					success: False,
					error: ErrorType::server_error(err.to_string()),
					message: err.to_string(),
				},
			},
		})?
		.0
		.filter_map(async |msg| match msg {
			Ok(msg) => match msg {
				Message::Text(text) => Some(
					serde_json::from_str(text.as_str())
						.inspect_err(|err| warn!("Error parsing text as JSON: {}", err))
						.map_err(ErrorType::server_error),
				),
				Message::Binary(bin) => Some(
					serde_json::from_slice(bin.as_ref())
						.inspect_err(|err| {
							warn!(
								"Error parsing binary `{}` as JSON: {}",
								String::from_utf8_lossy(bin.as_ref()),
								err
							);
						})
						.map_err(ErrorType::server_error),
				),
				_ => None,
			},
			Err(err) => {
				warn!("Error from websocket stream: {}", err);
				Some(Err(ErrorType::server_error(err)))
			}
		})
		.with(async |message| {
			Ok::<Message, TungsteniteError>(Message::Binary(
				serde_json::to_vec(&message)
					.inspect_err(|err| warn!("Error serializing message to JSON: {}", err))
					.map_err(|err| TungsteniteError::Io(IoError::other(err)))?
					.into(),
			))
		});

	Ok(stream)
}

/// Initialize a reqwest client that can be used across the application to make
/// requests. A request that hangs fails instead, so nothing waits on the API
/// forever.
fn initialize_client() -> Client {
	Client::builder()
		.connect_timeout(Duration::from_secs(10))
		.timeout(Duration::from_secs(30))
		.build()
		.expect("failed to initialize client")
}
