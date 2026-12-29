use config::ConfigError;
use headers::Error as HeaderError;
use inquire::InquireError;
use models::{ApiErrorResponse, ErrorType, iaac::IaacError};
use reqwest::Error as ReqwestError;

/// The error type for the CLI application. This is used to handle errors that
/// occur while executing commands, making requests to the API, and parsing
/// data.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
	/// The user is not logged in.
	#[error("user is not logged in")]
	NotLoggedIn,
	/// The saved login is for another instance than the one the command
	/// talks to. A login is only used with the instance it was saved for, so
	/// that its token is never sent to another one.
	#[error(
		"user is not logged in to {instance}. The saved login is for {saved} and is only used \
		 there: pass --token, or run `patr login --server {instance}`"
	)]
	LoggedInElsewhere {
		/// The address of the instance the command talks to
		instance: String,
		/// The address of the instance the saved login is for
		saved: String,
	},
	/// The user is not in any workspace.
	#[error("user is not in any workspace. Join or create one in the dashboard at {dashboard}")]
	NoWorkspace {
		/// The address of the dashboard of the instance the command talks to
		dashboard: String,
	},
	/// An upstream error that occurred while making a request to the API.
	#[error("{error}: {message}")]
	ApiError {
		/// What kind of error the API returned
		error: ErrorType,
		/// The API's description of what went wrong
		message: String,
	},
	/// A name or ID matched nothing.
	#[error("no {kind} named `{name}`")]
	NotFound {
		/// What kind of thing was looked up
		kind: String,
		/// The name or ID that was given
		name: String,
	},
	/// Required inputs weren't given, and there's no terminal to ask on.
	#[error("{}", missing_input_message(.flags))]
	MissingInput {
		/// The flags that were left out
		flags: Vec<MissingFlag>,
	},
	/// A confirmation wasn't given, and there's no terminal to ask on.
	#[error(
		"This needs to be confirmed.\nPass {flag} to confirm it, or run this command in a \
		 terminal to confirm it interactively."
	)]
	ConfirmationRequired {
		/// The flag that confirms it
		flag: String,
	},
	/// A value that an input doesn't accept.
	#[error("{0}")]
	InvalidInput(String),
	/// A confirmation was declined, or a question was left unanswered.
	#[error("Aborted.")]
	Aborted,
	/// A prompt couldn't be shown.
	#[error("{0}")]
	Prompt(InquireError),
	/// An error that occurred while parsing internal data.
	#[error("error parsing data: {0}")]
	ParseError(String),
	/// An error that occurred while making a request to the API.
	#[error("error making HTTP request: {0}")]
	NetworkError(#[from] ReqwestError),
	/// An error that occurred while trying to load the CLI state.
	#[error("error loading CLI state: {0}. Pass `--server` to run without it")]
	ConfigReadError(ConfigError),
	/// An error that occurred while trying to save the CLI state.
	#[error("error saving CLI state: {0}")]
	ConfigWriteError(ConfigError),
	/// An error that occurred while trying to parse an Iaac file.
	#[error("error parsing Iaac file: {0}")]
	IaacParseError(String),
	/// An error that occurred while applying an Iaac file.
	#[error("error applying Iaac file: {0}")]
	IaacError(#[from] IaacError),
	/// An error that occurred while running a runner.
	#[error("runner error: {0}")]
	RunnerError(String),
}

/// A required input that wasn't given
#[derive(Debug, Clone)]
pub struct MissingFlag {
	/// The flag as it's written on the command line
	pub flag: String,
	/// What the flag is for
	pub description: String,
}

/// What [`AppError::MissingInput`] prints: each missing flag with what it's
/// for, then how to give them
fn missing_input_message(flags: &[MissingFlag]) -> String {
	let width = flags
		.iter()
		.map(|missing| missing.flag.len())
		.max()
		.unwrap_or_default();
	let lines = flags
		.iter()
		.map(|MissingFlag { flag, description }| format!("  {flag:width$}  {description}"))
		.collect::<Vec<_>>()
		.join("\n");

	if flags.len() == 1 {
		format!(
			"Missing a required input:\n{lines}\nPass it on the command line, or run this \
			 command in a terminal to set it interactively."
		)
	} else {
		format!(
			"Missing required inputs:\n{lines}\nPass them on the command line, or run this \
			 command in a terminal to set them interactively."
		)
	}
}

impl AppError {
	/// Says which flag an unacceptable input was given to
	pub fn for_flag(self, flag: &str) -> Self {
		match self {
			Self::InvalidInput(message) => Self::InvalidInput(format!("{flag}: {message}")),
			other => other,
		}
	}
}

impl From<InquireError> for AppError {
	fn from(error: InquireError) -> Self {
		match error {
			InquireError::OperationCanceled | InquireError::OperationInterrupted => Self::Aborted,
			error => Self::Prompt(error),
		}
	}
}

impl From<ApiErrorResponse> for AppError {
	fn from(error: ApiErrorResponse) -> Self {
		Self::ApiError {
			error: error.body.error,
			message: error.body.message,
		}
	}
}

impl From<HeaderError> for AppError {
	fn from(error: HeaderError) -> Self {
		Self::ParseError(error.to_string())
	}
}
