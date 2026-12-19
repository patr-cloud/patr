use common::utils::observability::log_filter;
use tracing::{Level, level_filters::LevelFilter};

use crate::prelude::*;

/// The executor's own logs are kept whatever the executable is called. This
/// test's has a hash in its name, and the CLI's is `patr`.
#[test]
fn the_executors_logs_are_kept() {
	let filter = log_filter::<MockExecutor>(LevelFilter::DEBUG);

	for target in [module_path!(), "common::runner::controller", "models::api"] {
		assert!(filter.would_enable(target, &Level::DEBUG), "{target}");
		assert!(!filter.would_enable(target, &Level::TRACE), "{target}");
	}
	for target in ["common::queries", "hyper::client", "patr"] {
		assert!(!filter.would_enable(target, &Level::ERROR), "{target}");
	}
}
