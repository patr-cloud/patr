use serde::Serialize;
use serde_json::Value;

use crate::{prelude::*, tui::Form};

/// A command of the CLI. The struct holds its inputs, `#[derive(Command)]`
/// turns them into flags, and `execute` runs with every required one set.
pub trait Command: Sized {
	/// The context the command runs with, whose flags are added to it
	type Context: Context;
	/// What the command hands back to be printed
	type Output: CommandResult;

	/// Sets inputs from other inputs, or from what they point at. It runs once
	/// the flags are parsed, before the form opens, and sets nothing unless a
	/// command says otherwise.
	fn prepare(
		_inputs: &mut Inputs<Self>,
		_ctx: &Self::Context,
	) -> impl Future<Output = Result<(), AppError>>
	where
		Self: Form,
	{
		async { Ok(()) }
	}

	/// Runs the command
	fn execute(self, ctx: &Self::Context) -> impl Future<Output = Result<Self::Output, AppError>>;
}

/// The output of a command: the text to show, and the data behind it for
/// `-o json`
#[derive(Debug, Clone)]
pub struct Output<J> {
	/// The text version of the output
	pub text: String,
	/// The JSON version of the output
	pub json: J,
}

/// The `json` of an [`Output`] for a command that has no JSON output
#[derive(Debug, Clone, Copy)]
pub struct NoJson;

/// Something a command can hand back
pub trait CommandResult {
	/// Whether there is anything to print for `-o json`
	const HAS_JSON: bool;

	/// Converts its JSON to a value, so that every command hands back the
	/// same type
	fn into_untyped(self) -> Output<Value>;

	/// Refuses an output type the command has nothing to print for
	fn supports(output: OutputType) -> Result<(), AppError> {
		if Self::HAS_JSON || matches!(output, OutputType::Text) {
			return Ok(());
		}

		Err(
			AppError::InvalidInput("this command has no JSON output".to_string())
				.for_flag("--output-type"),
		)
	}
}

impl<J> CommandResult for Output<J>
where
	J: Serialize,
{
	const HAS_JSON: bool = true;

	fn into_untyped(self) -> Output<Value> {
		let Self { text, json } = self;

		Output {
			text,
			json: json.to_json_value(),
		}
	}
}

impl CommandResult for Output<NoJson> {
	const HAS_JSON: bool = false;

	fn into_untyped(self) -> Output<Value> {
		let Self { text, json: NoJson } = self;

		Output {
			text,
			json: Value::Null,
		}
	}
}

impl From<Output<Value>> for CommandOutput {
	fn from(output: Output<Value>) -> Self {
		let Output { text, json } = output;

		Self { text, json }
	}
}
