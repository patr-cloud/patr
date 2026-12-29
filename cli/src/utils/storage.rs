use std::{
	fmt,
	fs::{OpenOptions, Permissions},
	io::Write,
	os::unix::fs::{OpenOptionsExt, PermissionsExt},
	path::PathBuf,
	str::FromStr,
};

use config::ConfigError;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use crate::prelude::*;

/// A release channel the CLI can track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "camelCase")]
#[value(rename_all = "kebab-case")]
pub enum Channel {
	/// Tracks `master` — stable releases.
	Stable,
	/// Tracks `staging` — pre-release builds, ahead of stable.
	Beta,
	/// Tracks `develop` — bleeding edge, updated on every commit.
	Alpha,
}

impl Channel {
	/// The channel this binary was built on. Falls back to [`Channel::Alpha`]
	/// for local/dev builds where CI hasn't set `PATR_BUILD_CHANNEL`.
	pub const BUILD: Self = {
		match option_env!("PATR_BUILD_CHANNEL") {
			Some(s) => match s.as_bytes() {
				b"stable" => Self::Stable,
				b"beta" => Self::Beta,
				_ => Self::Alpha,
			},
			None => Self::Alpha,
		}
	};
}

impl Default for Channel {
	fn default() -> Self {
		Self::BUILD
	}
}

impl fmt::Display for Channel {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Stable => "stable",
			Self::Beta => "beta",
			Self::Alpha => "alpha",
		})
	}
}

/// A server this machine is logged in to, with its login there.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
	/// The server, as the address its dashboard is opened at. Every entry
	/// has one, Patr Cloud's included.
	#[serde(
		rename = "serverUrl",
		serialize_with = "write_instance",
		deserialize_with = "read_instance"
	)]
	pub instance: Instance,
	/// The user's access token.
	pub token: BearerToken,
	/// The currently selected workspace id.
	pub current_workspace: Option<Uuid>,
}

/// Writes a server's instance as its address.
fn write_instance<S: Serializer>(instance: &Instance, serializer: S) -> Result<S::Ok, S::Error> {
	serializer.collect_str(instance)
}

/// Reads a server's instance from its address.
fn read_instance<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Instance, D::Error> {
	String::deserialize(deserializer)?
		.parse()
		.map_err(Error::custom)
}

/// State and stored data of the CLI. Written to a single `config.json` whether
/// or not the user is logged in; the `target_channel` field persists across
/// login/logout.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
	/// Release channel that `patr upgrade` tracks. Defaults to the channel
	/// the binary was built on.
	#[serde(default)]
	pub target_channel: Channel,
	/// The servers this machine is logged in to, at most one per instance.
	#[serde(default)]
	pub servers: Vec<Server>,
}

impl AppState {
	/// The file the state is kept in: the path in `CONFIG_PATH`, or else the
	/// in-repo `config/cli.json` in a debug build and the OS-level file in a
	/// release one.
	fn path() -> PathBuf {
		PathBuf::from_str(&std::env::var("CONFIG_PATH").unwrap_or_else(|_| {
			if cfg!(debug_assertions) {
				concat!(env!("CARGO_MANIFEST_DIR"), "/../config/cli.json").to_string()
			} else {
				crate::utils::config_local_dir()
					.to_string_lossy()
					.to_string()
			}
		}))
		.unwrap()
	}

	/// Load the state from the config file. If the config file does not exist,
	/// return the default state.
	///
	/// Only that one file is read. A login is a token and the server it is
	/// for, so two files laid over each other could pair one's token with the
	/// other's server.
	pub fn load() -> Result<Self, AppError> {
		config::Config::builder()
			.add_source(config::File::with_name(&Self::path().to_string_lossy()).required(false))
			.build()
			.map_err(AppError::ConfigReadError)?
			.try_deserialize()
			.map_err(AppError::ConfigReadError)
	}

	/// Save the state to the config file. If the config file does not exist, it
	/// will be created.
	pub fn save(self) -> Result<(), AppError> {
		let config_dir = Self::path();
		std::fs::create_dir_all(config_dir.parent().expect("Failed to get parent directory"))
			.map_err(|err| AppError::ConfigWriteError(ConfigError::Message(err.to_string())))?;
		// The state holds the user's token, so only its owner can read it.
		OpenOptions::new()
			.write(true)
			.create(true)
			.truncate(true)
			.mode(0o600)
			.open(config_dir)
			.and_then(|mut file| {
				file.set_permissions(Permissions::from_mode(0o600))?;
				file.write_all(
					&serde_json::to_vec(&self).expect("Failed to serialize the CLI state"),
				)
			})
			.map_err(|err| AppError::ConfigWriteError(ConfigError::Message(err.to_string())))
	}

	/// The login this machine has for `instance`, if it has one.
	pub fn server(&self, instance: &Instance) -> Option<&Server> {
		self.servers
			.iter()
			.find(|server| server.instance == *instance)
	}

	/// The same login, to change it.
	pub fn server_mut(&mut self, instance: &Instance) -> Option<&mut Server> {
		self.servers
			.iter_mut()
			.find(|server| server.instance == *instance)
	}
}
