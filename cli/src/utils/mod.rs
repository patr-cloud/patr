/// The client used to make requests to the Patr API
mod client;
/// The storage module, used to store data between CLI sessions such as the
/// user's API token or access token + refresh token
mod storage;

pub use self::{client::*, storage::*};

/// Constants used in the CLI
pub mod constants {
	use headers::UserAgent;

	/// The base URL for the Patr API.
	///
	/// `PATR_TEST_API_BASE_URL` is a test-only hook: the integration suite sets
	/// it so the CLI talks to a stub server instead of a real API. CI never
	/// sets it for release builds, so shipped binaries always get the values
	/// below.
	pub const API_BASE_URL: &str = match option_env!("PATR_TEST_API_BASE_URL") {
		Some(url) => url,
		None => {
			if cfg!(debug_assertions) {
				"http://localhost:3000"
			} else {
				"https://api.patr.cloud"
			}
		}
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

/// Clears the terminal screen and moves the cursor to the top-left.
pub fn clear_screen() {
	let _ = crossterm::execute!(
		std::io::stderr(),
		crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
		crossterm::cursor::MoveTo(0, 0)
	);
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
