/// The client for the Patr API to get runner data for a given workspace.
pub mod client;
/// The configuration for the runner.
pub mod config;
/// Extensions traits for the `Either` type.
pub mod ext_traits;
/// OTLP observability setup for managed-mode runners.
pub mod observability;
/// Reading secret values from the Patr-hosted OpenBao proxy.
pub mod secrets;

/// The constants module contains all the constants that are used throughout
/// the runner Project.
pub mod constants {
	use std::time::Duration;

	use semver::Version;

	/// The version of the database. This is used to determine whether the
	/// database needs to be migrated or not. This is always set to the manifest
	/// version in Cargo.toml.
	pub const DATABASE_VERSION: Version = macros::version!();

	/// Part of every spec hash. Bumped only when how things are applied
	/// changes, which applies everything again.
	pub const SPEC_VERSION: u32 = 1;

	/// How often the controller queues every key, whether or not anything
	/// named it. 30 seconds in debug mode.
	pub const CONTROLLER_SWEEP_INTERVAL: Duration = if cfg!(debug_assertions) {
		Duration::from_secs(30)
	} else {
		Duration::from_secs(5 * 60)
	};

	/// How long a key queued with the controller waits before it is
	/// reconciled, so a burst of events for it is one reconcile.
	pub const CONTROLLER_DEBOUNCE: Duration = Duration::from_secs(1);

	/// How long the controller waits after the first failure, of a key's
	/// reconcile or of a sweep. It doubles with each failure in a row.
	pub const CONTROLLER_INITIAL_BACKOFF: Duration = Duration::from_secs(1);

	/// The longest a key waits after its reconcile fails.
	pub const CONTROLLER_MAX_BACKOFF: Duration = Duration::from_secs(5 * 60);

	/// How many sweeps in a row can fail to list what to reconcile before the
	/// controller gives up.
	pub const CONTROLLER_MAX_FAILED_SWEEPS: u32 = 5;

	/// How many times in a row a deployment's reconcile fails before it is
	/// reported as errored.
	pub const CONTROLLER_FAILURES_BEFORE_ERRORED: u32 = 2;

	/// How long until the controller looks again at a deployment that is still
	/// deploying.
	pub const CONTROLLER_DEPLOYING_RECHECK: Duration = Duration::from_secs(5);

	/// How long until the controller looks again at a deployment that should
	/// be deleted here, but that the API still has on this runner.
	pub const CONTROLLER_UNCONFIRMED_DELETE_RECHECK: Duration = Duration::from_secs(30);

	/// How often the database is resynced with the API, besides on every
	/// connect. 30 seconds in debug mode.
	pub const WEBSOCKET_RESYNC_INTERVAL: Duration = if cfg!(debug_assertions) {
		Duration::from_secs(30)
	} else {
		Duration::from_secs(15 * 60)
	};

	/// How long connecting to the API can take before it counts as failed.
	pub const WEBSOCKET_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

	/// How long the WebSocket loop waits after the first failure, to connect
	/// or to resync. It doubles with each failure in a row.
	pub const WEBSOCKET_INITIAL_BACKOFF: Duration = Duration::from_secs(1);

	/// The longest the WebSocket loop waits before connecting again.
	pub const WEBSOCKET_MAX_RECONNECT_BACKOFF: Duration = Duration::from_secs(60);

	/// How many resyncs in a row can fail to write to the database before the
	/// runner gives up.
	pub const WEBSOCKET_MAX_FAILED_RESYNC_WRITES: u32 = 5;
}
