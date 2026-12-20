#![feature(exitcode_exit_method)]

//! A CLI tool for interacting and managing your Patr resources.
//!
//! The binary (`patr`) is a thin wrapper around this library — everything lives
//! here so the integration tests in `tests/` can drive commands directly.

/// All items related to running the CLI goes here
pub mod app;
/// What a command is, and how one is run.
pub mod command;
/// All the commands, arguments and the functionalities for it.
pub mod commands;
/// What a command runs with: who it runs as, and on which workspace.
pub mod context;
/// The errors thrown by the CLI.
pub mod error;
/// The prompts and forms a command asks its inputs with.
pub mod tui;
/// Utilities module for helper functions, structs, and enums.
pub mod utils;

/// A prelude that re-exports commonly used items.
pub mod prelude {
	pub use macros::Command;
	pub use models::prelude::*;
	pub use tracing::{debug, error, info, instrument, trace, warn};

	pub use crate::{
		app::{CommandOutput, OutputType},
		command::{Command, CommandResult, NoJson, Output},
		commands::{AppArgs, GlobalArgs, GlobalCommand},
		context::{Actor, AuthContext, Confirmation, Context, LocalContext, WorkspaceContext},
		error::{AppError, MissingFlag},
		tui::{Inputs, Page, Searchable},
		utils::{
			AppState,
			AuthState,
			Channel,
			SearchAndSelect,
			ToJsonValue,
			TtyExpectable,
			WorkspacedArgs,
			clear_screen,
			constants,
			make_request,
		},
	};
}
