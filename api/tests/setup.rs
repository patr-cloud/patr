use std::{collections::BTreeMap, net::SocketAddr, sync::Once};

#[cfg(feature = "cloud")]
use api::utils::config::{CloudflareConfig, GitHubOAuthConfig, IpInfoConfig, SocialLoginConfig};
use api::{
	app::AppState,
	prelude::{ActorClientType, UserLoginType},
	routes::{
		api_patr_cloud,
		loki_patr_cloud,
		openbao_patr_cloud,
		registry_patr_cloud,
		registry_patr_cloud::{endpoint::RegistryEndpoint, request::RegistryUnprocessedApiRequest},
	},
	utils::config::{
		AppConfig,
		DatabaseConfig,
		EmailConfig,
		LogsConfig,
		MetricsConfig,
		OAuthClientConfig,
		OAuthConfig,
		OpenBaoConfig,
		OpenTelemetryConfig,
		RedisConfig,
		RegistryConfig,
		RunningEnvironment,
		S3Config,
		ServerConfig,
		TracingConfig,
	},
};
use aws_credential_types::Credentials;
use aws_sdk_s3::Client as S3Client;
use axum_test::{TestResponse, TestServer};
use http::header;
use models::{
	ApiRequest,
	api::{ApiEndpoint, SignUpMode},
	rbac::Permission,
	utils::{Headers, Uuid},
};
use preprocess::Preprocessable;
use rand::{RngExt as _, distr::Alphanumeric};
use rustis::client::PubSubStream;
use serde::Serialize;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{
	MaybeTlsStream,
	WebSocketStream,
	tungstenite::{Error as TungsteniteError, client::IntoClientRequest as _},
};
use wiremock::{
	Mock,
	MockServer,
	ResponseTemplate,
	matchers::{method, path_regex},
};

static TRACING: Once = Once::new();

#[allow(dead_code)]
pub struct TestSetup {
	web: TestServer,
	api: TestServer,
	registry: TestServer,
	loki: TestServer,
	openbao: TestServer,
	state: AppState,
	cloudflare_mock: MockServer,
	permission_ids: BTreeMap<String, Uuid>,
}

/// Generate a fully-random IPv4 for the per-call `X-Real-IP` header.
///
/// Used by [`TestSetup::make_web_dashboard_call`] and
/// [`TestSetup::make_api_call`] so each call lands in its own per-IP rate-limit
/// bucket. With shared Redis across tests this prevents helpers like
/// `create_test_user` from polluting the bucket for concurrent tests, and
/// removes the need for blanket `clear_rate_limits()` calls in fixtures.
fn random_ipv4() -> std::net::Ipv4Addr {
	rand::rng().random::<u32>().into()
}

impl TestSetup {
	/// The test database pool. Exposed for helpers that need to tweak DB state
	/// directly (e.g. marking a domain as verified) without going through the
	/// real API flow.
	pub(crate) fn database(&self) -> &sqlx::Pool<api::prelude::DatabaseType> {
		&self.state.database
	}

	/// The shared `AppState`. Exposed so the conformance harness can build a
	/// combined router (registry + docker-login) bound to a real port that
	/// reads the same DB/redis/S3 the seeding helpers write to.
	pub(crate) fn state(&self) -> &AppState {
		&self.state
	}

	/// Serve the web routes in another sign-up mode, from the same state. A
	/// second [`setup`] can't take over from this one: the password pepper and
	/// the JWT secret are random per call, so it would reject every user and
	/// session made here.
	pub async fn set_sign_up_mode(&mut self, sign_up_mode: SignUpMode) {
		self.state.config.sign_up_mode = sign_up_mode;
		self.web = serve_web(
			TcpListener::bind("127.0.0.1:0")
				.await
				.expect("failed to bind the web server"),
			&self.state,
		)
		.await;
	}

	/// Make a typed API call using `ApiRequest<E>`.
	///
	/// All headers (including `authorization` and `user_agent`) are provided
	/// through the typed headers struct in the request. A fresh random IPv4
	/// is injected as `X-Real-IP` per call — see [`random_ipv4`].
	pub async fn make_web_dashboard_call<E>(&self, request: ApiRequest<E>) -> TestResponse
	where
		E: ApiEndpoint,
		E::RequestBody: Serialize,
		E::RequestHeaders: Headers,
		E::RequestPath: std::fmt::Display,
		E::RequestQuery: Serialize,
	{
		let path_str = request.path.to_string();
		let query_str = serde_qs::to_string(&request.query).unwrap_or_default();
		let full_path = if query_str.is_empty() {
			path_str
		} else {
			format!("{}?{}", path_str, query_str)
		};

		let mut req = self.web.method(E::METHOD, &full_path);
		req = req.add_header("X-Real-IP", random_ipv4().to_string());
		let header_map = request.headers.to_header_map();
		for (name, value) in header_map.iter() {
			req = req.add_header(name.clone(), value.to_str().unwrap());
		}
		req.json(&request.body).await
	}

	/// Make a web dashboard call with the typed request's path, query and
	/// headers, but send `body` instead of the typed body. Used for bodies the
	/// request type can't express, such as a value its enums don't have.
	pub async fn make_web_dashboard_raw_call<E>(
		&self,
		request: ApiRequest<E>,
		body: serde_json::Value,
	) -> TestResponse
	where
		E: ApiEndpoint,
		E::RequestHeaders: Headers,
		E::RequestPath: std::fmt::Display,
		E::RequestQuery: Serialize,
	{
		let path_str = request.path.to_string();
		let query_str = serde_qs::to_string(&request.query).unwrap_or_default();
		let full_path = if query_str.is_empty() {
			path_str
		} else {
			format!("{}?{}", path_str, query_str)
		};

		let mut req = self.web.method(E::METHOD, &full_path);
		req = req.add_header("X-Real-IP", random_ipv4().to_string());
		let header_map = request.headers.to_header_map();
		for (name, value) in header_map.iter() {
			req = req.add_header(name.clone(), value.to_str().unwrap());
		}
		req.json(&body).await
	}

	/// Make a raw GET against the api-routed server, for a request the typed
	/// helpers can't express: a deliberately malformed query, or one whose
	/// redirect is the result. Redirects are not followed.
	pub async fn make_raw_api_get(&self, path: &str) -> TestResponse {
		self.api
			.get(path)
			.add_header("X-Real-IP", random_ipv4().to_string())
			.await
	}

	/// Make a raw GET against the api-routed server with a bearer token.
	pub async fn make_raw_api_get_authed(&self, path: &str, token: &str) -> TestResponse {
		self.api
			.get(path)
			.add_header("X-Real-IP", random_ipv4().to_string())
			.add_header("Authorization", format!("Bearer {token}"))
			.await
	}

	/// Make a raw POST against the api-routed server with a bearer token.
	pub async fn make_raw_api_post_authed(&self, path: &str, token: &str) -> TestResponse {
		self.api
			.post(path)
			.add_header("X-Real-IP", random_ipv4().to_string())
			.add_header("Authorization", format!("Bearer {token}"))
			.await
	}

	/// Make a raw form-encoded POST against the api-routed server, with
	/// optional HTTP Basic credentials, as `/token` takes.
	pub async fn make_raw_api_form_post(
		&self,
		path: &str,
		form: &[(&str, &str)],
		basic_auth: Option<(&str, &str)>,
	) -> TestResponse {
		self.make_raw_api_form_post_from_ip(path, form, basic_auth, random_ipv4().into())
			.await
	}

	/// [`Self::make_raw_api_form_post`] from a fixed IP.
	pub async fn make_raw_api_form_post_from_ip(
		&self,
		path: &str,
		form: &[(&str, &str)],
		basic_auth: Option<(&str, &str)>,
		ip: std::net::IpAddr,
	) -> TestResponse {
		let mut request = self
			.api
			.post(path)
			.add_header("X-Real-IP", ip.to_string())
			.form(form);

		if let Some((id, secret)) = basic_auth {
			use base64::{Engine as _, prelude::BASE64_STANDARD};
			let encoded = BASE64_STANDARD.encode(format!("{id}:{secret}"));
			request = request.add_header("Authorization", format!("Basic {encoded}"));
		}

		request.await
	}

	/// Make a typed API call against the routes configured for
	/// `ActorClientType::UserLogin(UserLoginType::ApiToken)` authentication. Use this for any test
	/// that presents a `patr_at_…` API token in the
	/// `Authorization` header — the WebDashboard-routed server rejects it as
	/// a malformed access token.
	///
	/// A fresh random IPv4 is injected as `X-Real-IP` per call.
	pub async fn make_api_call<E>(&self, request: ApiRequest<E>) -> TestResponse
	where
		E: ApiEndpoint,
		E::RequestBody: Serialize,
		E::RequestHeaders: Headers,
		E::RequestPath: std::fmt::Display,
		E::RequestQuery: Serialize,
	{
		let path_str = request.path.to_string();
		let query_str = serde_qs::to_string(&request.query).unwrap_or_default();
		let full_path = if query_str.is_empty() {
			path_str
		} else {
			format!("{}?{}", path_str, query_str)
		};

		let mut req = self.api.method(E::METHOD, &full_path);
		req = req.add_header("X-Real-IP", random_ipv4().to_string());
		let header_map = request.headers.to_header_map();
		for (name, value) in header_map.iter() {
			req = req.add_header(name.clone(), value.to_str().unwrap());
		}
		req.json(&request.body).await
	}

	/// Open a WebSocket to a stream endpoint on the API host. Takes the
	/// endpoint's path and headers rather than an [`ApiRequest`], whose
	/// WebSocket body only the server side can build. Returns the status the
	/// upgrade was refused with, if it was.
	pub async fn connect_api_websocket(
		&self,
		path: impl std::fmt::Display,
		headers: impl Headers,
	) -> Result<WebSocketStream<MaybeTlsStream<TcpStream>>, http::StatusCode> {
		let mut url = self
			.api
			.server_url(&path.to_string())
			.expect("the api server has no address");
		url.set_scheme("ws")
			.expect("failed to switch the url to ws");
		let mut client_request = url
			.as_str()
			.into_client_request()
			.expect("invalid websocket request");
		client_request.headers_mut().insert(
			"X-Real-IP",
			random_ipv4()
				.to_string()
				.parse()
				.expect("invalid X-Real-IP"),
		);
		client_request.headers_mut().extend(headers.to_header_map());

		match tokio_tungstenite::connect_async(client_request).await {
			Ok((websocket, _)) => Ok(websocket),
			Err(TungsteniteError::Http(response)) => Err(response.status()),
			Err(err) => panic!("failed to connect the websocket: {err}"),
		}
	}

	/// Same as [`make_api_call`] but pins the request's `X-Real-IP` to a
	/// specific IP. Used by tests that exercise IP-keyed behaviour like API
	/// token IP restrictions.
	pub async fn make_api_call_from_ip<E>(
		&self,
		request: ApiRequest<E>,
		client_ip: std::net::IpAddr,
	) -> TestResponse
	where
		E: ApiEndpoint,
		E::RequestBody: Serialize,
		E::RequestHeaders: Headers,
		E::RequestPath: std::fmt::Display,
		E::RequestQuery: Serialize,
	{
		let path_str = request.path.to_string();
		let query_str = serde_qs::to_string(&request.query).unwrap_or_default();
		let full_path = if query_str.is_empty() {
			path_str
		} else {
			format!("{}?{}", path_str, query_str)
		};

		let mut req = self.api.method(E::METHOD, &full_path);
		req = req.add_header("X-Real-IP", client_ip.to_string());
		let header_map = request.headers.to_header_map();
		for (name, value) in header_map.iter() {
			req = req.add_header(name.clone(), value.to_str().unwrap());
		}
		req.json(&request.body).await
	}

	/// Same as [`make_web_dashboard_call`] but pins `X-Real-IP` to a
	/// fixed IP. Used by tests that exercise IP-keyed behaviour on
	/// web-dashboard-only endpoints (like the auth flow's per-IP rate
	/// limits).
	pub async fn make_web_dashboard_call_from_ip<E>(
		&self,
		request: ApiRequest<E>,
		client_ip: std::net::IpAddr,
	) -> TestResponse
	where
		E: ApiEndpoint,
		E::RequestBody: Serialize,
		E::RequestHeaders: Headers,
		E::RequestPath: std::fmt::Display,
		E::RequestQuery: Serialize,
	{
		let path_str = request.path.to_string();
		let query_str = serde_qs::to_string(&request.query).unwrap_or_default();
		let full_path = if query_str.is_empty() {
			path_str
		} else {
			format!("{}?{}", path_str, query_str)
		};

		let mut req = self.web.method(E::METHOD, &full_path);
		req = req.add_header("X-Real-IP", client_ip.to_string());
		let header_map = request.headers.to_header_map();
		for (name, value) in header_map.iter() {
			req = req.add_header(name.clone(), value.to_str().unwrap());
		}
		req.json(&request.body).await
	}

	/// Make a typed registry call using `RegistryUnprocessedApiRequest<E>`.
	///
	/// All endpoint-specific headers (including `authorization`) are provided
	/// through the typed headers struct. `User-Agent` is added automatically
	/// since registry endpoint headers don't include it.
	pub async fn make_registry_call<E>(
		&self,
		request: RegistryUnprocessedApiRequest<E>,
	) -> TestResponse
	where
		E: RegistryEndpoint,
		E::RequestPath: std::fmt::Display,
		E::RequestHeaders: Headers,
		E::RequestQuery: Serialize,
		<E::RequestPath as Preprocessable>::Processed: Send,
		<E::RequestQuery as Preprocessable>::Processed: Send,
	{
		let path_str = request.path.to_string();
		let query_str = serde_qs::to_string(&request.query).unwrap_or_default();
		let full_path = if query_str.is_empty() {
			path_str
		} else {
			format!("{}?{}", path_str, query_str)
		};

		let mut req = self.registry.method(E::METHOD, &full_path);
		req = req.add_header(header::USER_AGENT, "cargo-test");
		let header_map = request.headers.to_header_map();
		for (name, value) in header_map.iter() {
			req = req.add_header(name.clone(), value.to_str().unwrap());
		}

		let body_bytes = axum::body::to_bytes(request.body, usize::MAX)
			.await
			.unwrap();
		if body_bytes.is_empty() {
			req.await
		} else {
			req.bytes(body_bytes).await
		}
	}

	/// Make a raw HTTP call to the loki TestServer.
	pub async fn make_loki_call(
		&self,
		method: http::Method,
		path: &str,
		headers: Vec<(http::HeaderName, &str)>,
		body: Vec<u8>,
	) -> TestResponse {
		let mut req = self.loki.method(method, path);
		for (name, value) in headers {
			req = req.add_header(name, value);
		}
		if body.is_empty() {
			req.await
		} else {
			req.bytes(axum::body::Bytes::from(body)).await
		}
	}

	/// Make a raw HTTP call to the openbao TestServer.
	///
	/// Mirrors [`make_loki_call`] for the OpenBao read proxy, which speaks
	/// OpenBao's own API rather than a typed Patr endpoint.
	pub async fn make_openbao_call(
		&self,
		method: http::Method,
		path: &str,
		headers: Vec<(http::HeaderName, &str)>,
	) -> TestResponse {
		let mut req = self.openbao.method(method, path);
		for (name, value) in headers {
			req = req.add_header(name, value);
		}
		req.await
	}

	/// Read a secret's value straight out of OpenBao, bypassing the API.
	///
	/// Lets a test assert what was actually stored. Returns `None` when
	/// OpenBao holds no value at that path.
	pub async fn read_openbao_secret(&self, workspace_id: Uuid, secret_id: Uuid) -> Option<String> {
		let response = reqwest::Client::new()
			.get(format!(
				"{}/v1/secret/data/{}/{}",
				self.state.config.open_bao.endpoint.trim_end_matches('/'),
				workspace_id,
				secret_id
			))
			.header("X-Vault-Token", &self.state.config.open_bao.token)
			.send()
			.await
			.expect("failed to reach OpenBao");

		if !response.status().is_success() {
			return None;
		}

		response
			.json::<serde_json::Value>()
			.await
			.expect("invalid JSON from OpenBao")
			.pointer("/data/data/value")
			.and_then(|value| value.as_str())
			.map(String::from)
	}

	/// Delete a secret's value straight out of OpenBao, bypassing the API.
	///
	/// Used to set up the "metadata row exists but the value is gone" case.
	pub async fn delete_openbao_secret(&self, workspace_id: Uuid, secret_id: Uuid) {
		reqwest::Client::new()
			.delete(format!(
				"{}/v1/secret/metadata/{}/{}",
				self.state.config.open_bao.endpoint.trim_end_matches('/'),
				workspace_id,
				secret_id
			))
			.header("X-Vault-Token", &self.state.config.open_bao.token)
			.send()
			.await
			.expect("failed to reach OpenBao");
	}

	/// The versions of a secret OpenBao still holds, straight from its KV v2
	/// metadata, keyed by version number. Empty if the secret isn't there.
	pub async fn read_openbao_versions(&self, workspace_id: Uuid, secret_id: Uuid) -> Vec<String> {
		let response = reqwest::Client::new()
			.get(format!(
				"{}/v1/secret/metadata/{}/{}",
				self.state.config.open_bao.endpoint.trim_end_matches('/'),
				workspace_id,
				secret_id
			))
			.header("X-Vault-Token", &self.state.config.open_bao.token)
			.send()
			.await
			.expect("failed to reach OpenBao");

		if !response.status().is_success() {
			return Vec::new();
		}

		response
			.json::<serde_json::Value>()
			.await
			.expect("invalid JSON from OpenBao")
			.pointer("/data/versions")
			.and_then(|versions| versions.as_object())
			.map(|versions| versions.keys().cloned().collect())
			.unwrap_or_default()
	}

	/// Make a raw HTTP call to the registry TestServer (no typed endpoint).
	///
	/// Mirrors [`make_loki_call`] for the registry server. Used for raw-OCI
	/// behaviors the typed `make_registry_call` can't express — an anonymous
	/// request (no Authorization header), a native manifest DELETE, etc.
	pub async fn make_registry_raw_call(
		&self,
		method: http::Method,
		path: &str,
		headers: Vec<(http::HeaderName, &str)>,
		body: Vec<u8>,
	) -> TestResponse {
		let mut req = self.registry.method(method, path);
		req = req.add_header(header::USER_AGENT, "cargo-test");
		for (name, value) in headers {
			req = req.add_header(name, value);
		}
		if body.is_empty() {
			req.await
		} else {
			req.bytes(axum::body::Bytes::from(body)).await
		}
	}

	/// Get the direct URL to the upstream Loki container (for querying logs).
	pub fn upstream_loki_url(&self) -> &str {
		&self.state.config.opentelemetry.logs.endpoint
	}

	/// Get the websocket URL for a path on the API server.
	pub fn api_ws_url(&self, path: &str) -> String {
		let mut url = self
			.api
			.server_address()
			.expect("api test server should have an address");
		url.set_scheme("ws").expect("ws is a valid scheme");
		url.join(path.trim_start_matches('/'))
			.expect("path should be a valid URL")
			.to_string()
	}

	/// Count the Cloudflare KV writes made to a key.
	pub async fn cloudflare_kv_writes(&self, key: &str) -> usize {
		let suffix = format!("/values/{key}");
		self.cloudflare_mock
			.received_requests()
			.await
			.unwrap_or_default()
			.iter()
			.filter(|request| {
				request.method == http::Method::PUT && request.url.path().ends_with(&suffix)
			})
			.count()
	}

	/// Subscribe to the events the bridge publishes to a runner. The bridge only
	/// publishes to runners that are online.
	pub async fn subscribe_to_runner_events(
		&self,
		workspace_id: Uuid,
		runner_id: Uuid,
	) -> PubSubStream {
		let mut stream = self.state.redis.create_pub_sub();
		stream
			.subscribe(api::redis::keys::runner_events(&workspace_id, &runner_id))
			.await
			.expect("failed to subscribe to runner events");
		stream
	}

	/// The body of the last Cloudflare KV write made to a key, if any.
	pub async fn last_cloudflare_kv_write(&self, key: &str) -> Option<serde_json::Value> {
		let suffix = format!("/values/{key}");
		self.cloudflare_mock
			.received_requests()
			.await
			.unwrap_or_default()
			.iter()
			.rev()
			.find(|request| {
				request.method == http::Method::PUT && request.url.path().ends_with(&suffix)
			})
			.map(|request| {
				serde_json::from_slice(&request.body).expect("KV write body should be JSON")
			})
	}

	/// Look up the UUID of a permission by the strongly-typed `Permission`
	/// enum. Uses the cached `permission_ids` populated at setup time.
	pub fn get_permission_id(&self, permission: Permission) -> Uuid {
		let key = permission.to_string();
		*self
			.permission_ids
			.get(&key)
			.unwrap_or_else(|| panic!("permission '{}' not found in cached IDs", key))
	}

	/// Every request the Cloudflare mock has received, oldest first.
	pub async fn cloudflare_requests(&self) -> Vec<wiremock::Request> {
		self.cloudflare_mock
			.received_requests()
			.await
			.expect("the Cloudflare mock isn't recording requests")
	}

	/// Read a value at `key` from the test Redis. Returns `None` if missing.
	pub async fn get_redis_value(&self, key: &str) -> Option<String> {
		use rustis::commands::StringCommands;

		self.state
			.redis
			.get(key)
			.await
			.expect("failed to read redis key")
	}

	/// Write a value at `key` to the test Redis.
	pub async fn set_redis_value(&self, key: &str, value: &str) {
		use rustis::commands::StringCommands;

		self.state
			.redis
			.set(key, value)
			.await
			.expect("failed to write redis key");
	}

	/// Delete the value at `key` from the test Redis.
	pub async fn delete_redis_value(&self, key: &str) {
		use rustis::commands::GenericCommands;

		self.state
			.redis
			.del(key)
			.await
			.expect("failed to delete redis key");
	}

	/// Compute the current TOTP code for a base32-encoded secret. Used by MFA
	/// tests that need to submit a valid OTP.
	pub fn compute_totp(&self, secret_base32: &str) -> String {
		use totp_rs::{Algorithm as TotpAlgorithm, Builder, Secret};

		let secret = Secret::try_from_base32(secret_base32).expect("failed to decode TOTP secret");
		Builder::new()
			.with_algorithm(TotpAlgorithm::SHA1)
			.with_digits(6)
			.with_skew(1)
			.with_step_duration(30)
			.with_secret(secret)
			.build()
			.expect("failed to construct TOTP")
			.generate_current()
			.to_string()
	}

	/// Run an arbitrary SQL statement against the test database. Escape hatch
	/// for tests that need to nudge state directly (e.g. backdating an
	/// `*_expiry` column to simulate expiry).
	pub async fn execute_sql(&self, sql: &str) {
		sqlx::query(sqlx::AssertSqlSafe(sql))
			.execute(&self.state.database)
			.await
			.unwrap_or_else(|e| panic!("execute_sql failed for `{sql}`: {e}"));
	}

	/// Clear all rate limit keys from Redis. Useful in tests to reset rate
	/// limit state after setup helpers have made API calls.
	pub async fn clear_rate_limits(&self) {
		use rustis::commands::GenericCommands;

		let keys: Vec<String> = self
			.state
			.redis
			.keys("rateLimit:*")
			.await
			.expect("failed to fetch rate limit keys");

		if !keys.is_empty() {
			self.state
				.redis
				.del(keys)
				.await
				.expect("failed to delete rate limit keys");
		}
	}
}

/// Serve the routes that the web dashboard calls.
async fn serve_web(listener: TcpListener, state: &AppState) -> TestServer {
	TestServer::builder().save_cookies().build(axum::serve(
		listener,
		api_patr_cloud::setup_routes(
			state,
			&[ActorClientType::UserLogin(UserLoginType::WebLogin)],
		)
		.await
		.into_make_service_with_connect_info::<SocketAddr>(),
	))
}

/// The key `api/tests/Justfile` generates. Resolved against the manifest
/// directory because cargo runs tests from `api/`.
fn test_signing_key() -> String {
	let path = concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../config/oauth-signing-key.pem"
	);

	std::fs::read_to_string(path).unwrap_or_else(|err| {
		panic!(
			"could not read the OAuth signing key at `{path}`: {err}. Run the tests via `just \
			 api test`, which generates it."
		)
	})
}

/// Helps setup the test server and database for API tests. This is used by all
/// API tests, so it should be kept up to date and working.
pub async fn setup() -> Result<TestSetup, anyhow::Error> {
	// Bind listeners now and pass them to axum::serve below. Axum-test's
	// `http_transport_with_ip_port` has a drop-then-rebind race that collides
	// with other nextest processes; handing over a live listener avoids it.
	let api_listener = TcpListener::bind("127.0.0.1:0").await?;
	let web_listener = TcpListener::bind("127.0.0.1:0").await?;
	let registry_listener = TcpListener::bind("127.0.0.1:0").await?;
	let loki_listener = TcpListener::bind("127.0.0.1:0").await?;
	let openbao_listener = TcpListener::bind("127.0.0.1:0").await?;

	let web_bind_address = web_listener.local_addr()?;

	let password_pepper = rand::rng()
		.sample_iter(Alphanumeric)
		.map(char::from)
		.take(32)
		.collect::<String>();

	let jwt_secret = rand::rng()
		.sample_iter(Alphanumeric)
		.map(char::from)
		.take(64)
		.collect::<String>();

	let s3 = S3Config {
		endpoint: format!(
			"http://{}:{}",
			std::env::var("PATR_TEST_S3_HOST").expect("PATR_TEST_S3_HOST must be set"),
			std::env::var("PATR_TEST_S3_PORT").expect("PATR_TEST_S3_PORT must be set"),
		),
		region: "us-east-1".to_string(),
		bucket: "test-bucket".to_string(),
		key: "rustfsadmin".to_string(),
		secret: "rustfsadmin".to_string(),
		force_path_style: true,
	};

	let database = DatabaseConfig {
		host: std::env::var("PATR_TEST_POSTGRES_HOST")
			.expect("PATR_TEST_POSTGRES_HOST must be set"),
		port: std::env::var("PATR_TEST_POSTGRES_PORT")
			.expect("PATR_TEST_POSTGRES_PORT must be set")
			.parse()
			.expect("PATR_TEST_POSTGRES_PORT must be a u16"),
		user: std::env::var("PATR_TEST_POSTGRES_USER")
			.expect("PATR_TEST_POSTGRES_USER must be set"),
		password: std::env::var("PATR_TEST_POSTGRES_PASSWORD")
			.expect("PATR_TEST_POSTGRES_PASSWORD must be set"),
		database: std::env::var("PATR_TEST_POSTGRES_DB")
			.expect("PATR_TEST_POSTGRES_DB must be set"),
		connection_limit: 10,
	};

	let loki_endpoint = format!(
		"http://{}:{}",
		std::env::var("PATR_TEST_LOKI_HOST").expect("PATR_TEST_LOKI_HOST must be set"),
		std::env::var("PATR_TEST_LOKI_PORT").expect("PATR_TEST_LOKI_PORT must be set"),
	);

	let mimir_endpoint = format!(
		"http://{}:{}",
		std::env::var("PATR_TEST_MIMIR_HOST").expect("PATR_TEST_MIMIR_HOST must be set"),
		std::env::var("PATR_TEST_MIMIR_PORT").expect("PATR_TEST_MIMIR_PORT must be set"),
	);

	let redis = RedisConfig {
		host: std::env::var("PATR_TEST_REDIS_HOST").expect("PATR_TEST_REDIS_HOST must be set"),
		port: std::env::var("PATR_TEST_REDIS_PORT")
			.expect("PATR_TEST_REDIS_PORT must be set")
			.parse()
			.expect("PATR_TEST_REDIS_PORT must be a u16"),
		user: None,
		password: None,
		database: 0,
		secure: false,
	};

	let cloudflare_mock = MockServer::start().await;
	mount_cloudflare_mocks(&cloudflare_mock).await;

	let email = EmailConfig {
		host: "smtp.sendgrid.net".to_string(),
		port: 587,
		from: "no-reply@patr.cloud".to_string(),
		username: "apikey".to_string(),
		password: "SG.fake-api-key".to_string(),
		secure: true,
	};

	let config = AppConfig {
		server: ServerConfig {
			bind_address: web_bind_address,
			api_base_path: String::from("/"),
			base_domain: String::from("patr.cloud"),
		},
		password_pepper,
		jwt_secret,
		#[cfg(feature = "cloud")]
		primary_hosted_domain: String::from("testonpatr.cloud"),
		environment: if cfg!(debug_assertions) {
			RunningEnvironment::Development
		} else {
			RunningEnvironment::Production
		},
		email,
		s3: s3.clone(),
		database,
		redis,
		#[cfg(feature = "cloud")]
		cloudflare: CloudflareConfig {
			api_key: "fake-api-key".to_string(),
			account_id: "fake-account-id".to_string(),
			worker_namespace_id: "fake-worker-namespace-id".to_string(),
			turnstile_secret: "1x0000000000000000000000000000000AA".to_string(),
			primary_hosted_zone_id: "fake-hosted-zone-id".to_string(),
			base_url: format!("{}/client/v4/", cloudflare_mock.uri()),
		},
		opentelemetry: OpenTelemetryConfig {
			tracing: TracingConfig {
				endpoint: "".to_string(),
			},
			logs: LogsConfig {
				endpoint: loki_endpoint,
			},
			metrics: MetricsConfig {
				endpoint: mimir_endpoint,
				username: "".to_string(),
				password: "".to_string(),
			},
		},
		#[cfg(feature = "cloud")]
		ipinfo: IpInfoConfig {
			token: "".to_string(),
		},
		#[cfg(feature = "cloud")]
		social_login: SocialLoginConfig {
			github: GitHubOAuthConfig {
				client_id: "fake-github-client-id".to_string(),
				client_secret: "fake-github-client-secret".to_string(),
				callback_url: "http://localhost:3000/login/github".to_string(),
				connect_callback_url: "http://localhost:3000/profile/github/callback".to_string(),
			},
		},
		registry: RegistryConfig {
			service: "registry.patr.cloud".to_string(),
			realm: "http://localhost:3000/auth/docker-login".to_string(),
		},
		open_bao: OpenBaoConfig {
			endpoint: std::env::var("PATR_TEST_OPENBAO_ENDPOINT")
				.unwrap_or_else(|_| "http://localhost:18200".to_string()),
			token: std::env::var("PATR_TEST_OPENBAO_TOKEN")
				.unwrap_or_else(|_| "test-root-token".to_string()),
		},
		sign_up_mode: SignUpMode::Open,
		// One confidential and one public client, so tests can exercise both
		// forms of client authentication. The loopback redirect is the CLI's
		// shape, whose port is deliberately ignored when matching.
		oauth: OAuthConfig {
			signing_keys: vec![test_signing_key()],
			clients: [
				(
					"test-client".to_string(),
					OAuthClientConfig {
						name: "Test Client".to_string(),
						logo_url: "https://example.com/logo.svg".to_string(),
						client_uri: "https://example.com".to_string(),
						client_secret: Some("test-client-secret".to_string()),
						redirect_uris: vec!["http://localhost:19999/cb".to_string()],
						allowed_scopes: vec![
							"openid".to_string(),
							"profile".to_string(),
							"email".to_string(),
							"offline_access".to_string(),
						],
					},
				),
				(
					"test-public-client".to_string(),
					OAuthClientConfig {
						name: "Test Public Client".to_string(),
						logo_url: "https://example.com/logo.svg".to_string(),
						client_uri: "https://example.com".to_string(),
						client_secret: None,
						redirect_uris: vec!["http://127.0.0.1/callback".to_string()],
						allowed_scopes: vec!["openid".to_string(), "profile".to_string()],
					},
				),
			]
			.into_iter()
			.collect(),
		},
	};

	TRACING.call_once(|| {
		use tracing_subscriber::{
			filter::LevelFilter,
			fmt::{Layer as FmtLayer, format::FmtSpan},
			prelude::*,
		};

		tracing_subscriber::registry()
			.with(
				FmtLayer::new()
					.with_test_writer()
					.with_span_events(FmtSpan::NONE)
					.event_format(
						tracing_subscriber::fmt::format()
							.pretty()
							.with_ansi(true)
							.with_file(false)
							.without_time()
							.with_target(false)
							.with_source_location(false),
					)
					.with_filter(
						tracing_subscriber::filter::Targets::new()
							.with_target("api", LevelFilter::TRACE)
							.with_target("models", LevelFilter::TRACE),
					)
					.with_filter(LevelFilter::TRACE),
			)
			.init();
	});

	let state = api::build_state(config).await;

	api::db::initialize(&state)
		.await
		.map_err(|e| anyhow::anyhow!("error initializing database: {e}"))?;

	api::db::sync_oauth_clients(&state)
		.await
		.map_err(|e| anyhow::anyhow!("error syncing OAuth clients: {e}"))?;

	api::worker::initialize(&state)
		.await
		.map_err(|e| anyhow::anyhow!("error initializing worker: {e}"))?;

	// Every test process runs its own bridge against the shared database, so
	// each notification can be published more than once.
	tokio::spawn({
		let state = state.clone();
		async move { api::redis_publisher::run(&state).await }
	});

	// Seed deployment machine types (the table is created by db::initialize
	// but never populated).
	sqlx::query(
		r#"
		INSERT INTO deployment_machine_type (id, cpu_count, memory_count)
		VALUES
			('d47b2c5a-0001-4000-8000-000000000001', 1, 1),
			('d47b2c5a-0002-4000-8000-000000000002', 2, 4),
			('d47b2c5a-0004-4000-8000-000000000004', 4, 8)
		ON CONFLICT DO NOTHING;
		"#,
	)
	.execute(&state.database)
	.await
	.map_err(|e| anyhow::anyhow!("error seeding machine types: {e}"))?;

	// Create S3 bucket for registry blob/manifest storage.
	// Must use force_path_style(true) for RustFS in testcontainers.
	let s3_client = S3Client::from_conf(
		aws_sdk_s3::Config::builder()
			.behavior_version_latest()
			.region(aws_sdk_s3::config::Region::new(s3.region.clone()))
			.endpoint_url(s3.endpoint.clone())
			.credentials_provider(
				Credentials::builder()
					.access_key_id(&s3.key)
					.secret_access_key(&s3.secret)
					.provider_name("Static")
					.build(),
			)
			.force_path_style(true)
			.build(),
	);
	// Every test process races to create the same bucket; first one wins,
	// the rest get BucketAlreadyOwnedByYou.
	if let Err(err) = s3_client.create_bucket().bucket(&s3.bucket).send().await {
		let svc = err.into_service_error();
		if !matches!(
			&svc,
			aws_sdk_s3::operation::create_bucket::CreateBucketError::BucketAlreadyOwnedByYou(_) |
				aws_sdk_s3::operation::create_bucket::CreateBucketError::BucketAlreadyExists(_)
		) {
			return Err(anyhow::anyhow!("error creating S3 bucket: {svc}"));
		}
	}

	let api = TestServer::builder().build(axum::serve(
		api_listener,
		api_patr_cloud::setup_routes(
			&state,
			&[
				ActorClientType::UserLogin(UserLoginType::ApiToken),
				ActorClientType::UserLogin(UserLoginType::OAuthLogin),
				ActorClientType::ServiceAccount,
				ActorClientType::Runner,
			],
		)
		.await
		.into_make_service_with_connect_info::<SocketAddr>(),
	));

	let web = serve_web(web_listener, &state).await;

	let registry = TestServer::builder().build(axum::serve(
		registry_listener,
		registry_patr_cloud::setup_routes(&state)
			.await
			.into_make_service_with_connect_info::<SocketAddr>(),
	));

	let loki = TestServer::builder().build(axum::serve(
		loki_listener,
		loki_patr_cloud::setup_routes(&state)
			.await
			.into_make_service_with_connect_info::<SocketAddr>(),
	));

	let openbao = TestServer::builder().build(axum::serve(
		openbao_listener,
		openbao_patr_cloud::setup_routes(&state)
			.await
			.into_make_service_with_connect_info::<SocketAddr>(),
	));

	let permission_ids: BTreeMap<String, Uuid> = {
		use sqlx::Row;
		let rows = sqlx::query("SELECT id, name FROM permission")
			.fetch_all(&state.database)
			.await
			.map_err(|e| anyhow::anyhow!("error fetching permissions: {e}"))?;
		rows.into_iter()
			.map(|row| {
				let id: Uuid = row.get("id");
				let name: String = row.get("name");
				(name, id)
			})
			.collect()
	};

	Ok(TestSetup {
		web,
		api,
		registry,
		loki,
		openbao,
		state,
		cloudflare_mock,
		permission_ids,
	})
}

/// Helper to build a Cloudflare API envelope response.
fn cf_success(result: serde_json::Value) -> ResponseTemplate {
	ResponseTemplate::new(200).set_body_json(serde_json::json!({
		"success": true,
		"errors": [],
		"messages": [],
		"result": result
	}))
}

/// Mount wiremock stubs for all Cloudflare API endpoints used by the
/// application. Each stub returns a minimal valid response in the
/// standard Cloudflare envelope format.
async fn mount_cloudflare_mocks(server: &MockServer) {
	// POST /zones/*/custom_hostnames — AddCustomHostname
	Mock::given(method("POST"))
		.and(path_regex(r"^/client/v4/zones/[^/]+/custom_hostnames$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-custom-hostname-id",
			"hostname": "example.com",
			"ssl": {
				"status": "pending_validation",
				"method": "txt",
				"type": "dv",
				"validation_records": []
			},
			"status": "pending"
		})))
		.mount(server)
		.await;

	// PATCH /zones/*/custom_hostnames/* — EditCustomHostname
	// Specific override: any custom hostname id ending in `pending-hostname-id`
	// reports `status: "pending"` so tests can exercise the not-configured path.
	// Mounted with higher priority (lower numeric value) than the generic
	// PATCH below so this match wins for the specific id.
	Mock::given(method("PATCH"))
		.and(path_regex(
			r"^/client/v4/zones/[^/]+/custom_hostnames/pending-hostname-id$",
		))
		.respond_with(cf_success(serde_json::json!({
			"id": "pending-hostname-id",
			"hostname": "example.com",
			"ssl": {
				"status": "pending_validation",
				"method": "txt",
				"type": "dv",
				"validation_records": []
			},
			"status": "pending"
		})))
		.with_priority(1)
		.mount(server)
		.await;

	Mock::given(method("PATCH"))
		.and(path_regex(
			r"^/client/v4/zones/[^/]+/custom_hostnames/[^/]+$",
		))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-custom-hostname-id",
			"hostname": "example.com",
			"ssl": {
				"status": "active",
				"method": "txt",
				"type": "dv",
				"validation_records": []
			},
			"status": "active"
		})))
		.mount(server)
		.await;

	// GET /zones/*/custom_hostnames/* — GetCustomHostnameDetails
	Mock::given(method("GET"))
		.and(path_regex(
			r"^/client/v4/zones/[^/]+/custom_hostnames/[^/]+$",
		))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-custom-hostname-id",
			"hostname": "example.com",
			"ssl": {
				"status": "pending_validation",
				"method": "txt",
				"type": "dv",
				"validation_records": [
					{
						"txt_name": "_acme-challenge.example.com",
						"txt_value": "mock-txt-value"
					}
				]
			},
			"status": "pending",
			"ownership_verification": {
				"type": "txt",
				"name": "_cf-custom-hostname.example.com",
				"value": "mock-ownership-value"
			}
		})))
		.mount(server)
		.await;

	// DELETE /zones/*/custom_hostnames/* — DeleteCustomHostname
	Mock::given(method("DELETE"))
		.and(path_regex(
			r"^/client/v4/zones/[^/]+/custom_hostnames/[^/]+$",
		))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-custom-hostname-id"
		})))
		.mount(server)
		.await;

	// GET /zones — ListZones (the runner handshake looks up the hosted zone)
	Mock::given(method("GET"))
		.and(path_regex(r"^/client/v4/zones$"))
		.respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
			"success": true,
			"errors": [],
			"messages": [],
			"result": [{
				"id": "mock-zone-id",
				"name": "testonpatr.cloud",
				"account": { "id": "fake-account-id", "name": "mock" },
				"activated_on": "2024-01-01T00:00:00Z",
				"created_on": "2024-01-01T00:00:00Z",
				"modified_on": "2024-01-01T00:00:00Z",
				"meta": {
					"custom_certificate_quota": 0,
					"page_rule_quota": 3,
					"phishing_detected": false
				},
				"owner": { "type": "user", "id": null, "email": null },
				"permissions": [],
				"status": "active",
				"paused": false,
				"type": "full",
				"development_mode": 0,
				"name_servers": ["ns1.mock.com", "ns2.mock.com"],
				"account": { "id": "fake-account-id", "name": "mock-account" },
				"owner": { "type": "user", "id": "mock-owner-id", "email": "owner@mock.com" },
				"meta": {
					"custom_certificate_quota": 0,
					"page_rule_quota": 3,
					"phishing_detected": false
				},
				"permissions": [],
				"activated_on": "2024-01-01T00:00:00Z",
				"created_on": "2024-01-01T00:00:00Z",
				"modified_on": "2024-01-01T00:00:00Z"
			}],
			"result_info": {
				"page": 1,
				"per_page": 20,
				"total_pages": 1,
				"count": 1,
				"total_count": 1
			}
		})))
		.mount(server)
		.await;

	// POST /zones — CreateZone
	Mock::given(method("POST"))
		.and(path_regex(r"^/client/v4/zones$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-zone-id",
			"name": "testonpatr.cloud",
			"status": "active",
			"paused": false,
			"type": "full",
			"development_mode": 0,
			"name_servers": ["ns1.mock.com", "ns2.mock.com"]
		})))
		.mount(server)
		.await;

	// DELETE /zones/* — DeleteZone
	Mock::given(method("DELETE"))
		.and(path_regex(r"^/client/v4/zones/[^/]+$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-zone-id"
		})))
		.mount(server)
		.await;

	// PUT /accounts/*/storage/kv/namespaces/*/values/* — WriteKey
	Mock::given(method("PUT"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/storage/kv/namespaces/[^/]+/values/.+$",
		))
		.respond_with(cf_success(serde_json::json!(null)))
		.mount(server)
		.await;

	// DELETE /accounts/*/storage/kv/namespaces/*/values/* — DeleteKey
	Mock::given(method("DELETE"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/storage/kv/namespaces/[^/]+/values/.+$",
		))
		.respond_with(cf_success(serde_json::json!(null)))
		.mount(server)
		.await;

	// POST /accounts/*/cfd_tunnel — CreateTunnel
	Mock::given(method("POST"))
		.and(path_regex(r"^/client/v4/accounts/[^/]+/cfd_tunnel$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "00000000-0000-0000-0000-000000000000",
			"name": "mock-tunnel",
			"created_at": "2024-01-01T00:00:00Z",
			"deleted_at": null,
			"connections": [],
			"metadata": {}
		})))
		.mount(server)
		.await;

	// GET /accounts/*/cfd_tunnel/*/token — GetTunnelToken
	// (must be before the more general GET tunnel pattern)
	Mock::given(method("GET"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/cfd_tunnel/[^/]+/token$",
		))
		.respond_with(cf_success(serde_json::json!("mock-tunnel-token-value")))
		.mount(server)
		.await;

	// GET /accounts/*/cfd_tunnel/* — GetTunnel
	Mock::given(method("GET"))
		.and(path_regex(r"^/client/v4/accounts/[^/]+/cfd_tunnel/[^/]+$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "00000000-0000-0000-0000-000000000000",
			"name": "mock-tunnel",
			"created_at": "2024-01-01T00:00:00Z",
			"deleted_at": null,
			"connections": [],
			"metadata": {}
		})))
		.mount(server)
		.await;

	// Specific overrides: the tunnel ids `deleted-tunnel-id` and
	// `missing-tunnel-id` are already gone from Cloudflare (the first reads back
	// with `deleted_at` set, the second 404s), and deleting either fails, so
	// tests can exercise a handler treating them as already deleted. Mounted
	// with higher priority than the generic GET and DELETE tunnel stubs.
	Mock::given(method("GET"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/cfd_tunnel/deleted-tunnel-id$",
		))
		.respond_with(cf_success(serde_json::json!({
			"id": "00000000-0000-0000-0000-000000000000",
			"name": "mock-tunnel",
			"created_at": "2024-01-01T00:00:00Z",
			"deleted_at": "2024-01-01T00:00:00Z",
			"connections": [],
			"metadata": {}
		})))
		.with_priority(1)
		.mount(server)
		.await;

	Mock::given(method("GET"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/cfd_tunnel/missing-tunnel-id$",
		))
		.respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
			"success": false,
			"errors": [{ "code": 1003, "message": "Tunnel not found" }],
			"messages": [],
			"result": null
		})))
		.with_priority(1)
		.mount(server)
		.await;

	Mock::given(method("DELETE"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/cfd_tunnel/(deleted|missing)-tunnel-id$",
		))
		.respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
			"success": false,
			"errors": [{ "code": 1003, "message": "Tunnel not found" }],
			"messages": [],
			"result": null
		})))
		.with_priority(1)
		.mount(server)
		.await;

	// DELETE /accounts/*/cfd_tunnel/* — DeleteTunnel (called on runner removal)
	Mock::given(method("DELETE"))
		.and(path_regex(r"^/client/v4/accounts/[^/]+/cfd_tunnel/[^/]+$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "00000000-0000-0000-0000-000000000000",
			"name": "mock-tunnel",
			"created_at": "2024-01-01T00:00:00Z",
			"deleted_at": "2024-01-01T00:00:00Z",
			"connections": [],
			"metadata": {}
		})))
		.mount(server)
		.await;

	// PUT /accounts/*/cfd_tunnel/*/configurations — UpdateTunnelConfig
	Mock::given(method("PUT"))
		.and(path_regex(
			r"^/client/v4/accounts/[^/]+/cfd_tunnel/[^/]+/configurations$",
		))
		.respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
			"success": true,
			"errors": [],
			"messages": [],
			"result": {}
		})))
		.mount(server)
		.await;

	// POST /zones/*/dns_records — CreateDnsRecord, which returns the single
	// record it created. Mounted with higher priority than the catch-all below.
	Mock::given(method("POST"))
		.and(path_regex(r"^/client/v4/zones/[^/]+/dns_records$"))
		.respond_with(cf_success(serde_json::json!({
			"id": "mock-dns-record-id",
			"name": "mock.testonpatr.cloud",
			"type": "CNAME",
			"content": "mock.cfargotunnel.com",
			"ttl": 1,
			"proxiable": true,
			"proxied": true,
			"meta": {},
			"created_on": "2024-01-01T00:00:00Z",
			"modified_on": "2024-01-01T00:00:00Z"
		})))
		.with_priority(1)
		.mount(server)
		.await;

	// DNS records — catch-all for GET/POST/PUT/DELETE
	Mock::given(path_regex(r"^/client/v4/zones/[^/]+/dns_records"))
		.respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
			"success": true,
			"errors": [],
			"messages": [],
			"result": [],
			"result_info": {
				"page": 1,
				"per_page": 20,
				"total_pages": 1,
				"count": 0,
				"total_count": 0
			}
		})))
		.mount(server)
		.await;
}
