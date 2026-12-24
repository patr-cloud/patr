use std::sync::OnceLock;

use futures::{FutureExt, future};
use opentelemetry_sdk::logs::SdkLoggerProvider;
use tokio::{
	sync::mpsc,
	task,
	time::{self, Duration},
};
use tokio_util::sync::CancellationToken;

use crate::{db, prelude::*};

/// The controller: the one loop that reconciles.
///
/// It keeps when each key is due and nothing else. Upstream changes, backend
/// events and a periodic sweep queue keys, and each key's reconcile reads
/// what the database wants and what the backend has, and brings the second to
/// the first.
pub mod controller;

/// The SQLite reads and writes that the WebSocket loop and the controller
/// share.
pub mod db_helpers;

/// The WebSocket loop: the connection to the Patr API.
///
/// It keeps the database current, from the messages the API streams and from
/// a resync on every connect and on a timer, queues the keys they affect with
/// the controller, and sends the statuses the controller observes.
pub mod websocket;

/// The global cancellation token that will be used to cancel the tasks
/// when the runner is stopped. This token will be used to cancel all the
/// tasks that are running in the runner.
#[doc(hidden)]
pub(super) static GLOBAL_CANCEL_TOKEN: OnceLock<CancellationToken> = OnceLock::new();

/// The runner is the main struct that is used to run the resources.
///
/// It contains the executor, the database connection pool, and the settings for
/// the runner. The runner is created using the [`Runner::init`] function.
pub struct Runner<E>
where
	E: RunnerExecutor + Send + 'static,
{
	/// Database connection pool for SQLite access.
	database: sqlx::Pool<DatabaseType>,
	/// Runner configuration (settings, credentials, database, etc.).
	config: RunnerSettings<E::Settings>,
	/// The executor, connected to the backend.
	executor: E,
	/// OTLP logger provider for managed-mode log export
	logger_provider: SdkLoggerProvider,
}

impl<E> Runner<E>
where
	E: RunnerExecutor + Clone + Send + Sync + 'static,
{
	/// Initializes the runner. This function will create a new
	/// database connection pool and set up the global default subscriber for
	/// the runner. It returns an instance of the runner.
	#[instrument]
	pub async fn init() -> Result<Self, RunnerError> {
		let config = RunnerSettings::<E::Settings>::parse()?;

		Self::init_with_config(config).await
	}

	/// Initializes the runner with the given configuration. This function will
	/// set up the global default subscriber for the runner, connect to the
	/// database, and connect the executor to the backend. It returns an
	/// instance of the runner.
	#[instrument(skip(config))]
	pub async fn init_with_config(
		config: RunnerSettings<E::Settings>,
	) -> Result<Self, RunnerError> {
		// Our dependencies enable both of rustls' crypto backends, and with both
		// compiled in it can't auto-detect — pick one. Only aws-lc-rs has the
		// post-quantum key exchange.
		let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

		// Set up OTLP log layer for managed mode
		let logger_provider = crate::utils::observability::setup_tracing::<E>(&config)?;

		trace!("Initialized global logger");

		let database = db::connect(&config.database).await?;

		// Run schema migrations BEFORE E::initialize so the executor sees an
		// up-to-date schema if it ever needs to read from the database.
		db::initialize(&database, &config.clone().into_base()).await?;

		let executor = E::initialize(&config).await?;

		Ok(Self {
			database,
			config,
			executor,
			logger_provider,
		})
	}

	/// Run the runner. This function will start the WebSocket loop and the
	/// controller, and block until the exit signal is received or one of them
	/// fails.
	#[instrument(skip(self))]
	pub async fn run(self) -> Result<!, RunnerError> {
		let Self {
			database,
			config,
			executor,
			logger_provider,
		} = self;

		// Spawn the exit signal handler
		task::spawn(async move {
			info!("Listening for exit signal");
			exit_signal().await;

			warn!("Exit signal received. Gracefully stopping runner...");
			GLOBAL_CANCEL_TOKEN
				.get_or_init(CancellationToken::new)
				.cancel();

			time::sleep(Duration::from_secs(5)).await;
			info!("Runner has not quit gracefully for 5 seconds");
			info!("Send the exit signal again to force quit (data integrity not guaranteed)");

			exit_signal().await;
			std::process::exit(1);
		});

		let (reconcile_sender, reconcile_receiver) = mpsc::unbounded_channel();
		let (status_sender, status_receiver) = mpsc::unbounded_channel();

		// Neither goes on without the other: the first to stop cancels the
		// token, and the other stops at its next wait.
		let (controller, websocket) = future::join(
			async {
				// A database that has never been filled expects nothing, and the
				// controller would remove everything on the host. So it doesn't
				// start until a resync has completed, now or before an earlier
				// restart. The resync records that in the database.
				while query!(
					r#"
					SELECT
						value
					FROM
						meta_data
					WHERE
						id = 'last_resync';
					"#
				)
				.fetch_optional(&database)
				.await?
				.is_none()
				{
					// Looked for again in a second, unless the exit signal is received
					time::sleep(Duration::from_secs(1))
						.with_cancel_check()
						.await?;
				}

				controller::run(
					config.clone(),
					executor.clone(),
					database.clone(),
					reconcile_receiver,
					status_sender,
				)
				.await
			}
			.inspect(|_| {
				debug!("Controller has stopped");
				GLOBAL_CANCEL_TOKEN
					.get_or_init(CancellationToken::new)
					.cancel();
			}),
			websocket::run(
				config.clone(),
				executor.clone(),
				database.clone(),
				reconcile_sender,
				status_receiver,
			)
			.inspect(|_| {
				debug!("Database sync has stopped");
				GLOBAL_CANCEL_TOKEN
					.get_or_init(CancellationToken::new)
					.cancel();
			}),
		)
		.await;

		// Flush OTLP logs before exiting
		crate::utils::observability::flush_observability(logger_provider);

		info!("Runner exited");
		// The one that failed stops the other, which then reports the exit signal
		let result = match controller {
			Err(RunnerError::ExitSignalReceived) => websocket,
			controller => controller,
		};
		// A graceful exit isn't a failure, so it quits with code 0
		if let Err(RunnerError::ExitSignalReceived) = result {
			std::process::exit(0);
		}
		result
	}
}

/// Listen for the exit signal and stop the runner when the signal is received.
#[instrument]
async fn exit_signal() {
	let ctrl_c = async {
		tokio::signal::ctrl_c()
			.await
			.expect("Failed to listen for SIGINT");
	};

	#[cfg(unix)]
	let terminate = async {
		tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
			.expect("failed to install signal handler")
			.recv()
			.await;
	};

	#[cfg(not(unix))]
	let terminate = std::future::pending::<()>();

	tokio::select! {
		() = ctrl_c => (),
		() = terminate => (),
	}
	GLOBAL_CANCEL_TOKEN
		.get_or_init(CancellationToken::new)
		.cancel();
	info!("Shutdown signal received, shutting down runner gracefully");
}
