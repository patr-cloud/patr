use std::{
	fmt::{self, Display, Formatter},
	io::{ErrorKind, Write},
};

use clap::ValueEnum;
use futures::{StreamExt, stream::BoxStream};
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

	/// Sets inputs from other inputs, or from what they point at, or asks for
	/// them itself. It runs once the flags are parsed, before anything is
	/// asked for, and does nothing unless a command says otherwise.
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

/// The output of a command whose items arrive over time, each printed as it
/// does: its text on a line for the default output, and its JSON on a line
/// for `-o json` and `-o pretty-json` alike
pub struct Stream<T> {
	/// The items as they arrive. An error ends the command with it, after the
	/// items that came before it.
	pub items: BoxStream<'static, Result<T, AppError>>,
	/// The text version of an item
	pub text: fn(&T) -> String,
}

impl<T> Stream<T>
where
	T: Serialize,
{
	/// Writes each item to `out` as it arrives, on a line of its own, and
	/// flushes it. Whatever reads `out` going away ends it without an error.
	pub async fn write(self, output: OutputType, mut out: impl Write) -> Result<(), AppError> {
		let Self { mut items, text } = self;

		while let Some(item) = items.next().await {
			let item = item?;
			let line = match output {
				OutputType::Text => text(&item),
				OutputType::Json | OutputType::PrettyJson => {
					serde_json::to_string(&item).expect("Failed to serialize")
				}
			};

			match writeln!(out, "{line}").and_then(|()| out.flush()) {
				Ok(()) => {}
				Err(err) if err.kind() == ErrorKind::BrokenPipe => return Ok(()),
				Err(err) => panic!("failed printing to stdout: {err}"),
			}
		}

		Ok(())
	}
}

/// Bytes written to stdout exactly as they are, with nothing added
#[derive(Debug, Clone)]
pub struct Bytes<J> {
	/// What is written when the output is text
	pub bytes: Vec<u8>,
	/// What is printed under `-o json` and `-o pretty-json`
	pub json: J,
}

/// Something a command can hand back
pub trait CommandResult {
	/// Whether there is anything to print for `-o json`
	const HAS_JSON: bool;

	/// Prints it to stdout as the output type asks for, and hands back what
	/// it printed, with its JSON as a value so that every command hands back
	/// the same type. A stream has printed its items by then, so it hands
	/// back an empty output.
	fn print(self, output: OutputType) -> impl Future<Output = Result<Output<Value>, AppError>>;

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

	async fn print(self, output: OutputType) -> Result<Output<Value>, AppError> {
		let Self { text, json } = self;

		Ok(Output {
			text,
			json: json.to_json_value(),
		}
		.printed(output))
	}
}

impl CommandResult for Output<NoJson> {
	const HAS_JSON: bool = false;

	async fn print(self, output: OutputType) -> Result<Output<Value>, AppError> {
		let Self { text, json: NoJson } = self;

		Ok(Output {
			text,
			json: Value::Null,
		}
		.printed(output))
	}
}

impl<J> CommandResult for Bytes<J>
where
	J: Serialize,
{
	const HAS_JSON: bool = true;

	async fn print(self, output: OutputType) -> Result<Output<Value>, AppError> {
		let Self { bytes, json } = self;

		Ok(Bytes {
			bytes,
			json: json.to_json_value(),
		}
		.printed(output))
	}
}

impl CommandResult for Bytes<NoJson> {
	const HAS_JSON: bool = false;

	async fn print(self, output: OutputType) -> Result<Output<Value>, AppError> {
		let Self {
			bytes,
			json: NoJson,
		} = self;

		Ok(Bytes {
			bytes,
			json: Value::Null,
		}
		.printed(output))
	}
}

impl<T> CommandResult for Stream<T>
where
	T: Serialize,
{
	const HAS_JSON: bool = true;

	async fn print(self, output: OutputType) -> Result<Output<Value>, AppError> {
		self.write(output, std::io::stdout()).await?;

		Ok(Output {
			text: String::new(),
			json: Value::Null,
		})
	}
}

impl Output<Value> {
	/// Prints the output to stdout as the output type asks for
	fn printed(self, output: OutputType) -> Self {
		match output {
			OutputType::Text => println!("{}", self.text),
			OutputType::Json => println!(
				"{}",
				serde_json::to_string(&self.json).expect("Failed to serialize")
			),
			OutputType::PrettyJson => println!(
				"{}",
				serde_json::to_string_pretty(&self.json).expect("Failed to serialize")
			),
		}

		self
	}
}

impl Bytes<Value> {
	/// Writes the bytes to stdout as they are when the output is text, and
	/// prints the JSON otherwise. It hands back what it wrote, with the bytes
	/// as text, where what isn't UTF-8 is replaced. Whatever reads stdout
	/// going away ends it without an error.
	fn printed(self, output: OutputType) -> Output<Value> {
		let Self { bytes, json } = self;
		let printed = Output {
			text: String::from_utf8_lossy(&bytes).into_owned(),
			json,
		};

		match output {
			OutputType::Text => {
				let mut out = std::io::stdout();

				match out.write_all(&bytes).and_then(|()| out.flush()) {
					Ok(()) => {}
					Err(err) if err.kind() == ErrorKind::BrokenPipe => {}
					Err(err) => panic!("failed printing to stdout: {err}"),
				}

				printed
			}
			OutputType::Json | OutputType::PrettyJson => printed.printed(output),
		}
	}
}

/// A list of all possible output types generated by the CLI.
#[derive(Debug, Copy, Clone, Default, ValueEnum)]
#[value(rename_all = "kebab-case")]
pub enum OutputType {
	/// A plain text output.
	#[default]
	Text,
	/// A JSON output, minified.
	Json,
	/// A JSON output, pretty printed.
	PrettyJson,
}

impl Display for OutputType {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		match self {
			OutputType::Text => write!(f, "text"),
			OutputType::Json => write!(f, "json"),
			OutputType::PrettyJson => write!(f, "pretty-json"),
		}
	}
}
