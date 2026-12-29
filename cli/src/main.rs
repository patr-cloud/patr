//! A CLI tool for interacting and managing your Patr resources.
//!
//! This is a thin wrapper around the `cli` library — see `lib.rs`.

#[tokio::main]
async fn main() -> std::process::ExitCode {
	use std::process::ExitCode;

	use clap::Parser;
	use cli::{commands, prelude::*};
	use models::{ApiErrorResponseBody, utils::False};

	let AppArgs { args, command } = AppArgs::parse();

	// The saved state says which server a command talks to, so without it
	// only a command that names its server goes on.
	let state = match AppState::load() {
		Err(err) if args.server.is_some() => {
			eprintln!("{err}");
			eprintln!("Loading default state...");
			Ok(AppState::default())
		}
		state => state,
	};

	let output_format = args.output;
	let Ok(_) = async { commands::execute(command, args, state?).await }
		.await
		.map_err(|err| {
			let error_response = ApiErrorResponseBody {
				success: False,
				error: match &err {
					AppError::ApiError { error, .. } => *error,
					other => ErrorType::server_error(other),
				},
				message: err.to_string(),
			};
			eprintln!(
				"{}",
				match output_format {
					OutputType::Text => {
						sanitise(&err.to_string())
					}
					OutputType::Json => {
						serde_json::to_string(&error_response).expect("Failed to serialize error")
					}
					OutputType::PrettyJson => {
						serde_json::to_string_pretty(&error_response)
							.expect("Failed to serialize error")
					}
				}
			)
		})
	else {
		return ExitCode::FAILURE;
	};

	ExitCode::SUCCESS
}
