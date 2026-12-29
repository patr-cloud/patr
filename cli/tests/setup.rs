//! Shared harness for the CLI integration tests.

use std::{io::Write, net::TcpListener, ops::Range, path::PathBuf, process::Stdio, time::Duration};

use cli::prelude::*;
use models::{
	ApiErrorResponseBody,
	ApiSuccessResponseBody,
	api::{
		DeploymentType,
		GetApiEnvironmentResponse,
		SignUpMode,
		workspace::{
			GetResourcesInfoRequest,
			GetResourcesInfoResponse,
			GetWorkspaceInfoResponse,
			ResourceInfo,
			Workspace,
		},
	},
	utils::BearerToken,
};
use serde::Serialize;
use tempfile::NamedTempFile;
use tokio::sync::OnceCell;
use wiremock::{
	Mock,
	MockServer,
	Request,
	ResponseTemplate,
	matchers::{method, path, path_regex},
};

/// The name of every workspace the stub API is asked about, unless a test
/// mounts its own
pub const WORKSPACE_NAME: &str = "test-workspace";

/// The stub API every test talks to.
///
/// Where a debug build has Patr Cloud's API is set at compile time, so the
/// port is fixed and there can only ever be one server for the whole test
/// binary. Tests must therefore run single-threaded and [`reset`] between
/// cases.
///
/// What listens on that port is [`crate::stream`], which answers a stream
/// itself and hands every other request to the wiremock server this returns,
/// on a port of its own.
pub async fn server() -> &'static MockServer {
	static SERVER: OnceCell<MockServer> = OnceCell::const_new();

	SERVER
		.get_or_init(|| async {
			// Without the override the CLI is built against a real API base URL
			// — in debug that's localhost:3000, which the suite would happily
			// bind and then "pass" against, while also fighting a locally
			// running API for the port.
			let address = stub_address()
				.strip_prefix("http://")
				.expect("PATR_TEST_API_BASE_URL must be an http:// address");

			let listener = TcpListener::bind(address)
				.unwrap_or_else(|err| panic!("failed to bind the stub API on `{address}`: {err}"));
			let server = MockServer::start().await;

			crate::stream::serve(listener, *server.address());

			server
		})
		.await
}

/// The address the stub API listens on, which is where a debug build has
/// Patr Cloud's API when it is built with `PATR_TEST_API_BASE_URL`.
fn stub_address() -> &'static str {
	option_env!("PATR_TEST_API_BASE_URL").unwrap_or_else(|| {
		panic!(
			"the tests were built without PATR_TEST_API_BASE_URL, so the CLI points at `{}`. Run \
			 them via `just cli::test`.",
			Instance::Cloud.api()
		)
	})
}

/// The stub API as a self-hosted instance, which is what a test gives
/// `--server` or saves in a state. Every request to it is under `/api`, on
/// the same stub.
pub fn self_hosted() -> Instance {
	stub_address()
		.parse()
		.expect("the stub API's address isn't one an instance has")
}

/// Mount `GET /api<route>`, which is where [`self_hosted`] has `GET <route>`,
/// answering with `body`.
pub async fn mount_self_hosted(server: &MockServer, route: &str, body: impl Serialize) {
	Mock::given(method("GET"))
		.and(path(format!("/api{route}")))
		.respond_with(success(body))
		.mount(server)
		.await;
}

/// Mount `GET /api/info`, which is what a server that `--server` names is
/// asked before anything else, answering as `deployment_type`.
pub async fn mount_server_info(server: &MockServer, deployment_type: DeploymentType) {
	Mock::given(method("GET"))
		.and(path("/api/info"))
		.respond_with(success(GetApiEnvironmentResponse {
			version: env!("CARGO_PKG_VERSION").to_string(),
			deployment_type,
			sign_up_mode: SignUpMode::Open,
		}))
		.mount(server)
		.await;
}

/// Drop every mock and recorded request from the previous test, and the
/// state it saved, and mount what every command that works on a workspace
/// reads first: the workspace itself, whose name it shows, on Patr Cloud and
/// on [`self_hosted`]. It is mounted with the lowest priority, so a test that
/// mounts `GET /workspace/{id}` itself gets its own.
pub async fn reset() -> &'static MockServer {
	let server = server().await;
	server.reset().await;
	crate::stream::reset();

	let _ = std::fs::remove_file(state_path());

	Mock::given(method("GET"))
		.and(path_regex("^(/api)?/workspace/[0-9a-f]{32}$"))
		.respond_with(|request: &Request| {
			let workspace_id = request
				.url
				.path()
				.trim_start_matches("/api")
				.trim_start_matches("/workspace/")
				.parse::<Uuid>()
				.expect("the path holds a workspace ID");

			success(GetWorkspaceInfoResponse {
				workspace: WithId::new(
					workspace_id,
					Workspace {
						name: WORKSPACE_NAME.to_string(),
						super_admin_id: Uuid::nil(),
					},
				),
			})
		})
		.with_priority(u8::MAX)
		.mount(server)
		.await;

	server
}

/// Where a command that saves its state writes it.
///
/// Without `CONFIG_PATH` that is the repo's `config/cli.json` in a debug
/// build, which holds the login of whoever runs the suite, so the recipe
/// points it at a temp file.
fn state_path() -> PathBuf {
	std::env::var("CONFIG_PATH")
		.map(PathBuf::from)
		.unwrap_or_else(|_| {
			panic!(
				"the tests were run without CONFIG_PATH, so a command that saves its state would \
				 write the repo's `config/cli.json`. Run them via `just cli::test`."
			)
		})
}

/// The state a command saved since the last [`reset`], if any did.
pub fn saved_state() -> Option<AppState> {
	let contents = std::fs::read(state_path()).ok()?;

	Some(serde_json::from_slice(&contents).expect("the saved state isn't a valid one"))
}

/// The state a command saved since the last [`reset`], as it is in the file.
pub fn saved_json() -> Option<serde_json::Value> {
	let contents = std::fs::read(state_path()).ok()?;

	Some(serde_json::from_slice(&contents).expect("the saved state isn't JSON"))
}

/// The ID that is `number`, for a fixture that needs one of many.
pub fn uuid(number: usize) -> Uuid {
	Uuid::parse_str(&format!("{number:032x}")).expect("32 hex digits are an ID")
}

/// The token of the login to [`self_hosted`] in [`state_on_both`].
pub const SELF_HOSTED_TOKEN: &str = "patrv1.self-hosted-token";

/// A state that is logged in to Patr Cloud alone, pointing at
/// `workspace_id`.
pub fn state(workspace_id: Uuid) -> AppState {
	AppState {
		target_channel: Channel::Alpha,
		servers: vec![Server {
			instance: Instance::Cloud,
			token: "patrv1.test-token".parse::<BearerToken>().unwrap(),
			current_workspace: Some(workspace_id),
		}],
	}
}

/// A state that is logged in to [`self_hosted`] alone, pointing at
/// `workspace_id`.
pub fn self_hosted_state(workspace_id: Uuid) -> AppState {
	AppState {
		target_channel: Channel::Alpha,
		servers: vec![Server {
			instance: self_hosted(),
			token: "patrv1.test-token".parse::<BearerToken>().unwrap(),
			current_workspace: Some(workspace_id),
		}],
	}
}

/// A state that is logged in to both: to Patr Cloud as [`state`] is, pointing
/// at `cloud_workspace`, and to [`self_hosted`] with [`SELF_HOSTED_TOKEN`],
/// pointing at `self_hosted_workspace`. The two logins share nothing, so a
/// test can tell which one a command used.
pub fn state_on_both(cloud_workspace: Uuid, self_hosted_workspace: Uuid) -> AppState {
	AppState {
		target_channel: Channel::Alpha,
		servers: vec![
			Server {
				instance: Instance::Cloud,
				token: "patrv1.test-token".parse::<BearerToken>().unwrap(),
				current_workspace: Some(cloud_workspace),
			},
			Server {
				instance: self_hosted(),
				token: SELF_HOSTED_TOKEN.parse::<BearerToken>().unwrap(),
				current_workspace: Some(self_hosted_workspace),
			},
		],
	}
}

/// A `200 OK` carrying the standard success envelope.
///
/// Built from the real response type rather than hand-written JSON so the
/// shape can't drift from what the CLI deserializes.
pub fn success(body: impl Serialize) -> ResponseTemplate {
	ResponseTemplate::new(200).set_body_json(ApiSuccessResponseBody {
		success: models::utils::True,
		response: body,
	})
}

/// A `200 OK` for a paginated list endpoint, including the `X-Total-Count`
/// header the CLI's response-header parsing requires.
pub fn success_list(body: impl Serialize, total_count: usize) -> ResponseTemplate {
	success(body).insert_header("x-total-count", total_count.to_string().as_str())
}

/// The API's error envelope for `error`, with that error's default status
/// code. Built from the real response type, like [`success`].
pub fn error(error: ErrorType) -> ResponseTemplate {
	ResponseTemplate::new(error.default_status_code().as_u16()).set_body_json(
		ApiErrorResponseBody {
			success: models::utils::False,
			error,
			message: error.message().into(),
		},
	)
}

/// Mount `GET <route>` as a list of `total` items that is served a page at a
/// time, as the API serves one: `body` builds the response from the positions
/// of the items on the page that was asked for, which is none of them past
/// the last page.
pub async fn mount_pages<B>(
	server: &MockServer,
	route: &str,
	total: usize,
	body: impl Fn(Range<usize>) -> B + Send + Sync + 'static,
) where
	B: Serialize,
{
	Mock::given(method("GET"))
		.and(path(route))
		.respond_with(move |request: &Request| {
			let param = |name: &str, default: usize| {
				request
					.url
					.query_pairs()
					.find(|(key, _)| key == name)
					.map_or(default, |(_, value)| {
						value.parse::<usize>().expect("a number in the query")
					})
			};

			let count = param("count", 20);
			let start = (param("page", 0) * count).min(total);

			success_list(body(start..(start + count).min(total)), total)
		})
		.mount(server)
		.await;
}

/// Mount `POST /workspace/{id}/resources-info`, which is where the names of
/// resources come from: each one that is asked about gets what `info` knows
/// of it, and one it knows nothing of is left out, as the API leaves out one
/// that is gone or that the caller can't view.
pub async fn mount_resources_info(
	server: &MockServer,
	workspace_id: Uuid,
	info: impl Fn(Uuid) -> Option<ResourceInfo> + Send + Sync + 'static,
) {
	Mock::given(method("POST"))
		.and(path(format!("/workspace/{workspace_id}/resources-info")))
		.respond_with(move |request: &Request| {
			let GetResourcesInfoRequest { resource_ids } = request
				.body_json()
				.expect("the request names the resources it asks about");

			success(GetResourcesInfoResponse {
				resources: resource_ids
					.into_iter()
					.map(|id| info(id).map(|info| WithId::new(id, info)))
					.collect(),
			})
		})
		.mount(server)
		.await;
}

/// The pages of `GET <route>` that were asked for, in order.
pub async fn pages_read(server: &MockServer, route: &str) -> Vec<String> {
	requests(server)
		.await
		.iter()
		.filter(|request| request.method.as_str() == "GET" && request.url.path() == route)
		.map(|request| {
			request
				.url
				.query_pairs()
				.find(|(key, _)| key == "page")
				.map(|(_, page)| page.into_owned())
				.expect("a list was read without saying which page")
		})
		.collect()
}

/// Write an IaaC config file to a temp file and hand back the handle.
///
/// The handle must stay alive for as long as the path is used — dropping it
/// deletes the file.
pub fn config_file(contents: &str) -> NamedTempFile {
	let mut file = NamedTempFile::with_suffix(".yml").expect("failed to create temp config file");
	file.write_all(contents.as_bytes())
		.expect("failed to write temp config file");
	file.flush().expect("failed to flush temp config file");
	file
}

/// Run `patr <argv>` against the stub API.
pub async fn run(state: AppState, argv: &[&str]) -> Result<Output<serde_json::Value>, AppError> {
	use clap::Parser;

	let AppArgs { args, command } =
		AppArgs::try_parse_from(std::iter::once("patr").chain(argv.iter().copied()))
			.expect("failed to parse args");

	cli::commands::execute(command, args, state).await
}

/// Run `patr <argv>` where it can't ask for anything, wherever the suite is
/// run from: under `-o json`, since a command only prompts when it prints
/// text. The suite's own stdin is a terminal when it is run by hand, so
/// without this a test of what a command refuses would stop at a prompt.
pub async fn run_unattended(
	state: AppState,
	argv: &[&str],
) -> Result<Output<serde_json::Value>, AppError> {
	run(state, &[argv, &["-o", "json"]].concat()).await
}

/// Run the `patr` binary with `argv`, with `state` as its saved login, a home
/// directory of its own and no terminal, and hand back what it printed and
/// how it ended. This is for what [`run`] can't show: what a stream prints,
/// which is written as it arrives and not handed back.
pub async fn run_binary(state: AppState, argv: &[&str]) -> std::process::Output {
	let home = tempfile::tempdir().expect("failed to create a home directory");
	let state_path = home.path().join("cli.json");

	std::fs::write(
		&state_path,
		serde_json::to_string(&state).expect("failed to serialize the CLI state"),
	)
	.expect("failed to write the CLI state");

	tokio::time::timeout(
		Duration::from_secs(30),
		tokio::process::Command::new(env!("CARGO_BIN_EXE_patr"))
			.args(argv)
			.env("HOME", home.path())
			.env("CONFIG_PATH", &state_path)
			.env_remove("XDG_DATA_HOME")
			.env_remove("PATR_TOKEN")
			.env_remove("PATR_WORKSPACE")
			.env_remove("PATR_OUTPUT_TYPE")
			.env_remove("PATR_SERVER")
			.stdin(Stdio::null())
			.kill_on_drop(true)
			.output(),
	)
	.await
	.expect("patr didn't end")
	.expect("failed to run patr")
}

/// Every request the stub server saw, in order.
pub async fn requests(server: &MockServer) -> Vec<Request> {
	server
		.received_requests()
		.await
		.expect("the stub server isn't recording requests")
}

/// Every request the stub server saw past the read of the workspace, which is
/// what every command that works on a workspace starts with, in order.
pub async fn requests_past_workspace(server: &MockServer) -> Vec<Request> {
	requests(server)
		.await
		.into_iter()
		.filter(|request| {
			let workspace_id = request
				.url
				.path()
				.trim_start_matches("/api")
				.trim_start_matches("/workspace/");

			!(request.method.as_str() == "GET" && workspace_id.parse::<Uuid>().is_ok())
		})
		.collect()
}

/// Every request the stub server saw past the read of the workspace, as its
/// method and its path, in order.
pub async fn routes(server: &MockServer) -> Vec<String> {
	requests_past_workspace(server)
		.await
		.iter()
		.map(|request| format!("{} {}", request.method, request.url.path()))
		.collect()
}

/// The body of the single request matching `wanted_method` + `wanted_path`,
/// deserialized. Panics if there isn't exactly one.
pub async fn sole_body<T: serde::de::DeserializeOwned>(
	server: &MockServer,
	wanted_method: &str,
	wanted_path: &str,
) -> T {
	let matching = requests(server)
		.await
		.into_iter()
		.filter(|req| req.method.as_str() == wanted_method && req.url.path() == wanted_path)
		.collect::<Vec<_>>();

	assert_eq!(
		matching.len(),
		1,
		"expected exactly one {wanted_method} {wanted_path}, got {}",
		matching.len()
	);

	matching[0]
		.body_json::<T>()
		.expect("failed to deserialize the request body")
}

/// Assert the stub server saw no mutating request. Asking for the names of
/// resources is a `POST`, but changes nothing.
pub async fn assert_no_writes(server: &MockServer) {
	let writes = requests(server)
		.await
		.into_iter()
		.filter(|req| matches!(req.method.as_str(), "POST" | "PATCH" | "PUT" | "DELETE"))
		.filter(|req| !req.url.path().ends_with("/resources-info"))
		.map(|req| format!("{} {}", req.method, req.url.path()))
		.collect::<Vec<_>>();

	assert!(
		writes.is_empty(),
		"expected no mutating requests, got: {writes:?}"
	);
}
