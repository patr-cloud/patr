use axum::{
	http::{HeaderName, HeaderValue, StatusCode},
	response::IntoResponse,
};
use axum_typed_websockets::Message;
use futures::StreamExt;
use models::{
	api::workspace::deployment::*,
	utils::{GenericResponse, WebSocketUpgrade},
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::{Message as RawMessage, client::IntoClientRequest};

use crate::prelude::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LokiResponse {
	streams: Vec<LokiStream>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LokiStream {
	values: Vec<(String, String)>,
}

/// Route to stream the logs of a deployment. This will stream logs from Loki
/// and return them to the user. The logs can be filtered by the start time.
pub async fn stream_deployment_logs(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: StreamDeploymentLogsPath {
					workspace_id,
					deployment_id,
				},
				query: StreamDeploymentLogsQueryProcessed { start_time, limit },
				headers:
					StreamDeploymentLogsRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: WebSocketUpgrade(upgrade),
			},
		database,
		redis: _,
		client_ip: _,
		actor_data: _,
		state,
	}: AuthenticatedAppRequest<'_, StreamDeploymentLogsRequest>,
) -> Result<AppResponse<StreamDeploymentLogsRequest>, ErrorType> {
	info!("Streaming logs for deployment: {}", deployment_id);

	query!(
		r#"
		SELECT
			id
		FROM
			deployment
		WHERE
			id = $1 AND
			deleted IS NULL;
		"#,
		deployment_id,
	)
	.fetch_optional(&mut **database)
	.await?
	.ok_or(ErrorType::ResourceDoesNotExist)?;

	// Look back 30 days, like `get_deployment_logs`, and never further, even
	// for a client's resume point: Loki rejects a tail spanning more than its
	// `max_query_length` (30d1h by default), which would fail every reconnect.
	let end = OffsetDateTime::now_utc();
	let earliest = end - time::Duration::days(30);
	let start = start_time.unwrap_or(earliest).max(earliest);

	let mut client_request = reqwest::Url::parse_with_params(
		&format!(
			"{}://{}/loki/api/v1/tail",
			if state
				.config
				.opentelemetry
				.logs
				.endpoint
				.starts_with("https")
			{
				"wss"
			} else {
				"ws"
			},
			state
				.config
				.opentelemetry
				.logs
				.endpoint
				.trim_start_matches("http://")
				.trim_start_matches("https://"),
		),
		&[
			("query", format!("{{deployment_id=\"{}\"}}", deployment_id)),
			("start", start.unix_timestamp_nanos().to_string()),
			("limit", limit.unwrap_or(100).to_string()),
		],
	)?
	.as_str()
	.into_client_request()?;
	client_request.headers_mut().insert(
		HeaderName::from_static("x-scope-orgid"),
		HeaderValue::from_str(&workspace_id.to_string()).unwrap(),
	);
	*client_request.method_mut() = Method::GET;

	let (mut stream, _) = tokio_tungstenite::connect_async(client_request)
		.await
		.inspect_err(|err| error!("Failed to stream from Loki: {}", err))?;

	AppResponse::builder()
		.body(GenericResponse(
			upgrade
				.on_upgrade(move |mut websocket| async move {
					let mut ping_interval = tokio::time::interval_at(
						Instant::now() + constants::WEBSOCKET_PING_INTERVAL,
						constants::WEBSOCKET_PING_INTERVAL,
					);
					ping_interval.set_missed_tick_behavior(MissedTickBehavior::Delay);

					loop {
						// Watch the browser as well as Loki. When the browser goes
						// away, stop at once and drop Loki's tail, which otherwise
						// holds one of the workspace's few tail slots until its next
						// line or for up to an hour. Reading the browser side also
						// lets its close frame be answered.
						let data = tokio::select! {
							data = stream.next() => data,
							message = websocket.recv() => match message {
								Some(Ok(Message::Close(_)) | Err(_)) | None => break,
								Some(Ok(_)) => continue,
							},
							_ = ping_interval.tick() => {
								let Ok(()) = websocket
									.send(Message::Ping(Default::default()))
									.await
									.inspect_err(|err| {
										debug!("Failed to send ping to client: {}", err);
									})
								else {
									break;
								};
								continue;
							},
						};
						let Some(data) = data else {
							break;
						};

						let Ok(data) = data.inspect_err(|err| {
							debug!("Failed to get data from Loki: {}", err);
						}) else {
							break;
						};

						let Ok(message) = match data {
							RawMessage::Text(text) => serde_json::from_str::<LokiResponse>(&text),
							RawMessage::Binary(bin) => serde_json::from_slice::<LokiResponse>(&bin),
							RawMessage::Close(_) => break,
							_ => continue,
						}
						.inspect_err(|err| {
							debug!("Failed to parse Loki message: {}", err);
						}) else {
							break;
						};

						let mut logs = message
							.streams
							.into_iter()
							.flat_map(|stream| stream.values)
							.map(|(timestamp, log)| DeploymentLog {
								timestamp: timestamp
									.parse::<i128>()
									.ok()
									.and_then(|ns| {
										OffsetDateTime::from_unix_timestamp_nanos(ns).ok()
									})
									.unwrap_or(OffsetDateTime::UNIX_EPOCH),
								log,
							})
							.collect::<Vec<_>>();

						logs.sort_by_key(|log| log.timestamp);

						let Ok(()) = websocket
							.send(Message::Item(StreamDeploymentLogsServerMsg::LogData {
								logs,
							}))
							.await
							.inspect_err(|err| {
								debug!("Failed to send logs to client: {}", err);
							})
						else {
							break;
						};
					}
					_ = websocket.send(Message::Close(None)).await;
					_ = websocket.close().await;
				})
				.into_response(),
		))
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
