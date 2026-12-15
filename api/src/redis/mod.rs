use rustis::client::Client;

use crate::{prelude::*, utils::config::RedisConfig};

/// A list of all the keys to store data in Redis
pub mod keys;

/// Connect to a Redis server using the given configuration
#[instrument(skip(config))]
pub async fn connect(config: &RedisConfig) -> Client {
	/// How long a Redis command may wait for its reply, in milliseconds.
	/// Without it, a Redis that is connected but not answering holds its
	/// callers forever.
	const COMMAND_TIMEOUT_MS: u64 = 5000;

	info!(
		"Connecting to Redis server `{}:{}`",
		config.host, config.port
	);
	Client::connect(format!(
		"{}://{}{}:{}/{}?command_timeout={}",
		if config.secure { "rediss" } else { "redis" },
		if let Some((username, password)) = config.user.as_ref().zip(config.password.as_ref()) {
			format!("{}:{}@", username, password)
		} else {
			"".to_string()
		},
		config.host,
		config.port,
		config.database,
		COMMAND_TIMEOUT_MS
	))
	.await
	.expect("Failed to connect to Redis")
}
