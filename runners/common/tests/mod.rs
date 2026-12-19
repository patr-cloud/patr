//! Tests for the common runner components, including the executor.
//!
//! These tests make sure that the controller and the WebSocket loop do what
//! they should against a mock executor, and that the local database holds up.

mod mock_executor;
mod setup;
mod utils;

mod config;
mod controller;
mod edge_cases;
mod managed_mode;
mod managed_server;
mod observability;
mod reconcile;
mod schema;
mod volumes;

mod prelude {
	pub use std::time::Duration;

	pub use common::prelude::*;
	pub use models::api::workspace::deployment::*;

	pub use crate::{mock_executor::*, setup::*, utils::*};
}
