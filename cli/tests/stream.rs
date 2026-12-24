//! The front of the stub API, which is what the CLI connects to.
//!
//! wiremock can't serve a websocket, so a request that opens one is answered
//! here, with what a test told it to send. Every other request is handed to
//! wiremock as it is, so a mock is mounted and a request is read there as
//! before.

use std::{
	net::{SocketAddr, TcpListener},
	sync::Mutex,
};

use axum::{
	Router,
	body::Body,
	extract::{
		Request,
		State,
		ws::{Message, WebSocket, WebSocketUpgrade, rejection::WebSocketUpgradeRejection},
	},
	http::header::{AUTHORIZATION, CONTENT_LENGTH, HOST, TRANSFER_ENCODING},
	response::Response,
};
use serde::Serialize;

/// How a stream ends once everything it holds was sent.
#[derive(Clone, Copy)]
pub enum End {
	/// The API closes it
	Closed,
	/// The connection goes away without a word
	Lost,
}

/// A stream that was opened.
#[derive(Debug)]
pub struct Opened {
	/// The path it was opened at
	pub path: String,
	/// The query it was opened with
	pub query: Vec<(String, String)>,
	/// The token it was opened with
	pub token: Option<String>,
}

/// What the next stream that is opened is sent, and every stream that was
/// opened.
struct Streams {
	messages: Vec<String>,
	end: End,
	opened: Vec<Opened>,
}

static STREAMS: Mutex<Streams> = Mutex::new(Streams {
	messages: Vec::new(),
	end: End::Closed,
	opened: Vec::new(),
});

/// The streams, whatever a test that failed left them as.
fn streams() -> std::sync::MutexGuard<'static, Streams> {
	STREAMS
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Forget what the last test told the streams to send, and the streams it
/// opened.
pub fn reset() {
	let mut streams = streams();

	streams.messages.clear();
	streams.end = End::Closed;
	streams.opened.clear();
}

/// Say what the next stream that is opened is sent, a message at a time, and
/// how it ends after the last one.
pub fn script(messages: impl IntoIterator<Item = impl Serialize>, end: End) {
	let mut streams = streams();

	streams.messages = messages
		.into_iter()
		.map(|message| serde_json::to_string(&message).expect("failed to serialize a message"))
		.collect();
	streams.end = end;
}

/// Every stream that was opened since the last [`reset`].
pub fn opened() -> Vec<Opened> {
	std::mem::take(&mut streams().opened)
}

/// Serve the stub API on `listener`, with wiremock at `wiremock` behind it.
/// It is served from a thread of its own, since it has to outlive the test
/// that starts it.
pub fn serve(listener: TcpListener, wiremock: SocketAddr) {
	listener
		.set_nonblocking(true)
		.expect("failed to set up the stub API's listener");

	std::thread::spawn(move || {
		tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.expect("failed to start the stub API")
			.block_on(async move {
				axum::serve(
					tokio::net::TcpListener::from_std(listener)
						.expect("failed to set up the stub API's listener"),
					Router::new()
						.fallback(front)
						.with_state((wiremock, reqwest::Client::new())),
				)
				.await
				.expect("the stub API stopped");
			});
	});
}

/// Answers a request: one that opens a websocket here, and any other with
/// what wiremock answers it with.
async fn front(
	State((wiremock, client)): State<(SocketAddr, reqwest::Client)>,
	upgrade: Result<WebSocketUpgrade, WebSocketUpgradeRejection>,
	request: Request,
) -> Response {
	let Ok(upgrade) = upgrade else {
		return forward(wiremock, client, request).await;
	};

	streams().opened.push(Opened {
		path: request.uri().path().to_string(),
		query: url::form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
			.into_owned()
			.collect(),
		token: request
			.headers()
			.get(AUTHORIZATION)
			.and_then(|token| token.to_str().ok())
			.map(str::to_string),
	});

	upgrade.on_upgrade(play)
}

/// Sends a stream what the test told it to, and ends it the way it said.
async fn play(mut socket: WebSocket) {
	let (messages, end) = {
		let streams = streams();

		(streams.messages.clone(), streams.end)
	};

	for message in messages {
		if socket.send(Message::Text(message.into())).await.is_err() {
			return;
		}
	}

	if let End::Closed = end {
		let _ = socket.send(Message::Close(None)).await;

		while let Some(Ok(_)) = socket.recv().await {}
	}
}

/// Hands a request to wiremock, and its answer back.
async fn forward(wiremock: SocketAddr, client: reqwest::Client, request: Request) -> Response {
	let (parts, body) = request.into_parts();
	let body = axum::body::to_bytes(body, usize::MAX)
		.await
		.expect("failed to read a request");

	let mut forwarded = client
		.request(
			parts.method,
			format!(
				"http://{wiremock}{}",
				parts
					.uri
					.path_and_query()
					.map(|path| path.as_str())
					.unwrap_or("/")
			),
		)
		.body(body);
	for (name, value) in &parts.headers {
		if name != HOST && name != CONTENT_LENGTH {
			forwarded = forwarded.header(name, value);
		}
	}

	let answer = forwarded
		.send()
		.await
		.expect("wiremock didn't answer a request");

	let mut response = Response::builder().status(answer.status());
	for (name, value) in answer.headers() {
		if name != CONTENT_LENGTH && name != TRANSFER_ENCODING {
			response = response.header(name, value);
		}
	}

	response
		.body(Body::from(
			answer
				.bytes()
				.await
				.expect("failed to read wiremock's answer"),
		))
		.expect("wiremock's answer isn't a response")
}
