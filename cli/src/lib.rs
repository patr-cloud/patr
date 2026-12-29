//! A CLI tool for interacting and managing your Patr resources.
//!
//! The binary (`patr`) is a thin wrapper around this library — everything lives
//! here so the integration tests in `tests/` can drive commands directly.

/// What a command is, and how one is run.
pub mod command;
/// All the commands, arguments and the functionalities for it.
pub mod commands;
/// What a command runs with: who it runs as, and on which workspace.
pub mod context;
/// The errors thrown by the CLI.
pub mod error;
/// A command's inputs, and the prompts it asks for them with.
pub mod tui;
/// Utilities module for helper functions, structs, and enums.
pub mod utils;

/// A prelude that re-exports commonly used items.
pub mod prelude {
	pub use macros::{Command, TuiGroup, TuiStruct};
	pub use models::prelude::*;
	pub use tracing::{debug, error, info, instrument, trace, warn};

	pub use crate::{
		command::{Bytes, Command, CommandResult, NoJson, Output, OutputType, Stream},
		commands::{AppArgs, GlobalArgs, GlobalCommand},
		context::{
			Actor,
			AuthContext,
			Confirmation,
			Context,
			LocalContext,
			ServerContext,
			WorkspaceContext,
		},
		error::{AppError, MissingFlag},
		tui::{Inputs, ListPatch, MapPatch, Page, Patch, Searchable},
		utils::{
			AppState,
			Channel,
			Server,
			ToJsonValue,
			at_least_one_second,
			check_timeout,
			constants,
			every_page,
			format_log_line,
			format_size,
			make_request,
			make_stream_request,
			resources_info,
			sanitise,
			wait_for,
		},
	};
}
