/// The client used to make requests to the Patr API
mod client;
/// The OAuth flow `patr login` runs, and the session it leaves behind
pub mod oauth;
/// The storage module, used to store data between CLI sessions such as the
/// user's API token or access token + refresh token
mod storage;

use std::{
	collections::{BTreeMap, BTreeSet},
	time::Duration,
};

use models::api::workspace::{
	GetResourcesInfoPath,
	GetResourcesInfoRequest,
	GetResourcesInfoRequestHeaders,
	ResourceInfo,
};
use tokio::time::Instant;

pub use self::{client::*, storage::*};
use crate::{prelude::*, tui::Input};

/// Constants used in the CLI
pub mod constants {
	use headers::UserAgent;

	/// The base URL for the Patr API.
	///
	/// `PATR_TEST_API_BASE_URL` is a test-only hook: the integration suite sets
	/// it so the CLI talks to a stub server instead of a real API. Only a debug
	/// build reads it, so a release binary always gets `https://api.patr.cloud`,
	/// whatever it was built with.
	pub const API_BASE_URL: &str = if cfg!(debug_assertions) {
		match option_env!("PATR_TEST_API_BASE_URL") {
			Some(url) => url,
			None => "http://localhost:3000",
		}
	} else {
		"https://api.patr.cloud"
	};

	/// The base URL for the Patr Frontend
	pub const FRONTEND_BASE_URL: &str = if cfg!(debug_assertions) {
		"http://localhost:3001"
	} else {
		"https://app.patr.cloud"
	};

	/// The user agent for the CLI
	pub const USER_AGENT: UserAgent = UserAgent::from_static(concat!(
		"patr-cli/",
		env!("CARGO_PKG_VERSION_MAJOR"),
		".",
		env!("CARGO_PKG_VERSION_MINOR"),
		".",
		env!("CARGO_PKG_VERSION_PATCH"),
	));

	/// The full semver string CI baked into this binary. For dev builds this
	/// falls back to `CARGO_PKG_VERSION`.
	pub const PATR_BUILD_VERSION: &str = match option_env!("PATR_BUILD_VERSION") {
		Some(v) => v,
		None => env!("CARGO_PKG_VERSION"),
	};

	/// GitHub `OWNER/REPO` that hosts releases.
	pub const GITHUB_REPO: &str = "patr-cloud/patr";
}

/// The location for config files for the CLI
pub fn config_dir() -> std::path::PathBuf {
	dirs::data_dir()
		.expect("Failed to get the system config directory")
		.join("patr")
		.join("cli")
		.join("config.json")
}

/// The location for the local config files for the CLI
pub fn config_local_dir() -> std::path::PathBuf {
	dirs::data_local_dir()
		.expect("Failed to get the user's config directory")
		.join("patr")
		.join("cli")
		.join("config.json")
}

/// Returns the path where the runner's config file is stored.
pub fn runner_config_path() -> std::path::PathBuf {
	dirs::data_local_dir()
		.expect("Failed to get local data directory")
		.join("patr")
		.join("cli")
		.join("runner.json")
}

/// Format a byte count as a human-readable string (GiB / MiB / KiB / B).
pub fn format_size(bytes: u64) -> String {
	const KIB: u64 = 1024;
	const MIB: u64 = KIB * 1024;
	const GIB: u64 = MIB * 1024;

	if bytes >= GIB {
		format!("{:.2} GiB", bytes as f64 / GIB as f64)
	} else if bytes >= MIB {
		format!("{:.2} MiB", bytes as f64 / MIB as f64)
	} else if bytes >= KIB {
		format!("{:.2} KiB", bytes as f64 / KIB as f64)
	} else {
		format!("{} B", bytes)
	}
}

/// Makes text that a workload or a user wrote safe to print to a terminal,
/// so that it can't move the cursor, clear the screen, set the title or
/// drive the terminal in any other way. Escape sequences are taken out,
/// colours included, and any other control character becomes `\u{fffd}`.
/// A newline and a tab are kept, and a `\r\n` becomes a newline.
///
/// This is for text output only: JSON is escaped as it is serialized.
pub fn sanitise(text: &str) -> String {
	let mut sanitised = String::with_capacity(text.len());
	let mut chars = text.chars().peekable();

	while let Some(character) = chars.next() {
		// What an escape sequence starts with, after its `ESC` if it has one
		let introducer = match character {
			'\n' | '\t' => {
				sanitised.push(character);
				continue;
			}
			'\r' if chars.peek() == Some(&'\n') => continue,
			'\x1b' => chars.next_if(|next| ('\x20'..='\x7e').contains(next)),
			'\u{9b}' => Some('['),
			'\u{90}' => Some('P'),
			'\u{98}' => Some('X'),
			'\u{9d}' => Some(']'),
			'\u{9e}' => Some('^'),
			'\u{9f}' => Some('_'),
			_ if character.is_control() => {
				sanitised.push(char::REPLACEMENT_CHARACTER);
				continue;
			}
			_ => {
				sanitised.push(character);
				continue;
			}
		};

		match introducer {
			// A control sequence: its parameters, then the byte that ends it
			Some('[') => {
				while chars
					.next_if(|next| ('\x20'..='\x3f').contains(next))
					.is_some()
				{}
				chars.next_if(|next| ('\x40'..='\x7e').contains(next));
			}
			// A string, such as the window's title: up to its terminator, or
			// the end of the line
			Some(']' | 'P' | 'X' | '^' | '_') => {
				while let Some(next) = chars.next_if(|next| *next != '\n') {
					match next {
						'\x07' | '\u{9c}' => break,
						'\x1b' => {
							chars.next_if_eq(&'\\');
							break;
						}
						_ => {}
					}
				}
			}
			// Any other escape sequence: intermediate bytes, then a final one
			Some('\x20'..='\x2f') => {
				while chars
					.next_if(|next| ('\x20'..='\x2f').contains(next))
					.is_some()
				{}
				chars.next_if(|next| ('\x30'..='\x7e').contains(next));
			}
			_ => {}
		}
	}

	sanitised
}

/// Reads every page of a list. `page` reads one of them, counted from zero,
/// [`ListResourceQuery::DEFAULT_PAGE_SIZE`] items at a time, and hands back
/// its items with how many there are across every page.
pub async fn every_page<T>(
	mut page: impl AsyncFnMut(usize) -> Result<(Vec<T>, usize), AppError>,
) -> Result<Vec<T>, AppError> {
	let mut items = vec![];

	loop {
		let (loaded, total) = page(items.len() / ListResourceQuery::DEFAULT_PAGE_SIZE).await?;

		let last = loaded.is_empty();
		items.extend(loaded);

		if last || items.len() >= total {
			return Ok(items);
		}
	}
}

/// Gets the name and the type of each of the resources, by its ID, in one
/// request. The name of a managed URL is the URL it serves. A resource that
/// isn't in the workspace any more is left out.
pub async fn resources_info(
	ctx: &WorkspaceContext,
	resource_ids: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, ResourceInfo>, AppError> {
	let resource_ids = resource_ids.into_iter().collect::<BTreeSet<_>>();

	if resource_ids.is_empty() {
		return Ok(BTreeMap::new());
	}

	let response = make_request(
		ApiRequest::<GetResourcesInfoRequest>::builder()
			.path(GetResourcesInfoPath {
				workspace_id: ctx.workspace_id,
			})
			.headers(GetResourcesInfoRequestHeaders {
				authorization: ctx.actor.token().clone(),
				user_agent: constants::USER_AGENT,
			})
			.body(GetResourcesInfoRequest { resource_ids })
			.build(),
	)
	.await?
	.body;

	Ok(response
		.resources
		.into_iter()
		.flatten()
		.map(|WithId { id, data }| (id, data))
		.collect())
}

/// A line of a log as text: when it was logged, in UTC, and what was logged,
/// with anything that could drive the terminal taken out
pub fn format_log_line(timestamp: time::OffsetDateTime, log: &str) -> String {
	format!(
		"{} {}",
		timestamp
			.to_offset(time::UtcOffset::UTC)
			.format(&time::format_description::well_known::Rfc3339)
			.unwrap_or_else(|_| timestamp.to_string()),
		sanitise(log)
	)
}

/// How often a command that waits for something reads it again
pub const WAIT_POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Refuses a `--timeout` of no seconds
pub fn at_least_one_second(timeout: &u64) -> Result<(), AppError> {
	if *timeout < 1 {
		return Err(AppError::InvalidInput(
			"it has to be at least 1 second".to_string(),
		));
	}

	Ok(())
}

/// Refuses a `--timeout` along with a `--no-timeout`
pub fn check_timeout(timeout: &Input<u64>, no_timeout: &Input<bool>) -> Result<(), AppError> {
	if timeout.is_given() && no_timeout.get() == Some(&true) {
		return Err(AppError::InvalidInput(
			"--timeout and --no-timeout can't be given together".to_string(),
		));
	}

	Ok(())
}

/// Waits for something to be in any one of the `targets` statuses, and hands
/// it back as it was last read. `read` reads it, along with its name and the status it is
/// in, and is called every [`WAIT_POLL_INTERVAL`]. Each status it goes
/// through is printed to stderr when the output is text.
///
/// No status ends the wait but one of `targets`, since what gets it there can come
/// from somewhere else while this waits. Running out of `timeout`, in
/// seconds, is an error, and without one it waits for as long as that takes.
pub async fn wait_for<T>(
	ctx: &LocalContext,
	targets: &[String],
	timeout: Option<u64>,
	read: impl AsyncFn() -> Result<(T, String, String), AppError>,
) -> Result<T, AppError> {
	let started = Instant::now();
	let mut last = None;

	loop {
		let (item, name, status) = read().await?;

		if targets.contains(&status) {
			return Ok(item);
		}

		if last.as_ref() != Some(&status) {
			if matches!(ctx.output, OutputType::Text) {
				eprintln!("`{name}` is {status}");
			}

			last = Some(status.clone());
		}

		let Some(timeout) = timeout else {
			tokio::time::sleep(WAIT_POLL_INTERVAL).await;

			continue;
		};
		let left = Duration::from_secs(timeout).saturating_sub(started.elapsed());

		if left.is_zero() {
			return Err(AppError::RunnerError(format!(
				"`{name}` wasn't {} after {timeout} seconds, and is still {status}",
				targets.join(" or ")
			)));
		}

		tokio::time::sleep(WAIT_POLL_INTERVAL.min(left)).await;
	}
}

/// A trait to convert a serde type to a JSON value. This is useful for
/// serializing types that implement `serde::Serialize` to a JSON value.
pub trait ToJsonValue {
	/// Convert the type to a JSON value
	fn to_json_value(&self) -> serde_json::Value;
}

impl<T> ToJsonValue for T
where
	T: serde::Serialize,
{
	fn to_json_value(&self) -> serde_json::Value {
		serde_json::to_value(self).expect("Failed to serialize to JSON")
	}
}

#[cfg(test)]
mod tests {
	use super::sanitise;

	#[test]
	fn plain_and_multi_byte_text_is_left_alone() {
		let text = "héllo wörld\t日本語 🚀\nsecond line";

		assert_eq!(sanitise(text), text);
	}

	#[test]
	fn colours_and_cursor_movement_are_taken_out() {
		assert_eq!(sanitise("\x1b[1;31merror\x1b[0m: failed"), "error: failed");
		assert_eq!(sanitise("\x1b[2J\x1b[Hcleared"), "cleared");
		assert_eq!(sanitise("\u{9b}31mred\u{9b}m"), "red");
	}

	#[test]
	fn a_title_is_taken_out_with_either_terminator() {
		assert_eq!(sanitise("\x1b]0;owned\x07after"), "after");
		assert_eq!(sanitise("\x1b]0;owned\x1b\\after"), "after");
		assert_eq!(sanitise("\u{9d}0;owned\u{9c}after"), "after");
	}

	#[test]
	fn a_string_that_never_ends_stops_at_the_end_of_its_line() {
		assert_eq!(sanitise("before\x1b]0;owned\nnext"), "before\nnext");
		assert_eq!(sanitise("before\x1bPowned"), "before");
	}

	#[test]
	fn other_escape_sequences_are_taken_out() {
		assert_eq!(sanitise("\x1bcreset"), "reset");
		assert_eq!(sanitise("\x1b(Bcharset"), "charset");
		assert_eq!(sanitise("ends in an escape\x1b"), "ends in an escape");
	}

	#[test]
	fn a_carriage_return_cannot_overwrite_the_line() {
		assert_eq!(sanitise("real\rfake"), "real\u{fffd}fake");
		assert_eq!(sanitise("windows\r\nline"), "windows\nline");
	}

	#[test]
	fn bare_control_characters_are_replaced() {
		assert_eq!(
			sanitise("a\x07b\x08c\x00d\x7fe\u{85}f"),
			"a\u{fffd}b\u{fffd}c\u{fffd}d\u{fffd}e\u{fffd}f"
		);
	}
}
