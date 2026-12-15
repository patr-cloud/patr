use std::time::{Duration, Instant};

/// Polls `check` every 50ms until it returns true or `timeout` elapses.
/// Panics if the timeout is reached.
pub async fn periodic_check<F: Fn() -> bool>(check: F, timeout: Duration) {
	let start = Instant::now();
	while start.elapsed() < timeout {
		if check() {
			return;
		}
		tokio::time::sleep(Duration::from_millis(50)).await;
	}
	assert!(check(), "periodic check timed out after {timeout:?}");
}

/// Polls `check` every 50ms until it returns true, or panics after `timeout`.
pub async fn wait_until(check: impl AsyncFn() -> bool, timeout: Duration) {
	let start = Instant::now();
	while start.elapsed() < timeout {
		if check().await {
			return;
		}
		tokio::time::sleep(Duration::from_millis(50)).await;
	}
	assert!(check().await, "condition not met after {timeout:?}");
}
