/// The client used to make requests to the Patr API
mod client;
/// The resource of a role binding, and what a binding is printed as
mod role_binding;
/// The storage module, used to store data between CLI sessions such as the
/// user's API token or access token + refresh token
mod storage;

pub use self::{client::*, role_binding::*, storage::*};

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
