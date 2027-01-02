use crate::{db, prelude::*, redis_publisher, utils, worker};

/// Starts the API server and its workers, and runs until it's told to shut
/// down. With `migrate`, it only sets the database up and returns.
pub async fn run(config: AppConfig, migrate: bool) {
	let (logger_provider, tracer_provider, meter_provider) = utils::setup_tracing(&config);

	tracing::info!("Config parsed. Running in {} mode", config.environment);

	tokio::spawn(async move {
		let ctrl_c = async {
			tokio::signal::ctrl_c()
				.await
				.expect("Failed to listen for SIGINT")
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
			_ = ctrl_c => (),
			_ = terminate => (),
		}

		tracing::info!("Received shutdown signal, cancelling all connections");
		crate::trigger_shutdown();
	});

	let state = crate::build_state(config).await;

	db::initialize(&state)
		.await
		.expect("error initializing database");

	worker::initialize(&state)
		.await
		.expect("error initializing worker");

	utils::assets::initialize(&state.config.s3).await;

	if migrate {
		println!("Migrations applied.");
		return;
	}

	futures::future::join3(
		super::serve(&state),
		redis_publisher::run(&state),
		worker::run(&state),
	)
	.await;

	utils::flush_tracing(logger_provider, tracer_provider, meter_provider);
}
