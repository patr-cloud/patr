use std::io::IsTerminal;

use inquire::Confirm;

use crate::prelude::*;

/// The flags of a context that adds none
#[derive(Debug, Clone, clap::Args)]
pub struct NoFlags {}

/// A command's own confirmation flag, such as `--yes` or `--force`.
/// `#[derive(Command)]` fills it in for a `flag` field of this type.
#[derive(Debug, Clone)]
pub struct Confirmation {
	/// Whether the flag was given
	pub given: bool,
	/// How the flag is written
	pub flag: &'static str,
}

/// The context of a command that needs nothing but this machine
#[derive(Debug, Clone)]
pub struct LocalContext {
	/// The state saved on this machine
	pub state: AppState,
	/// The output type that was asked for
	pub output: OutputType,
	/// Whether the command is run in a terminal
	pub tty: bool,
	/// Whether `--interactive` was given, which opens the command's form
	pub interactive: bool,
}

impl LocalContext {
	/// Creates the context. `--interactive` needs a terminal.
	pub fn new(state: AppState, output: OutputType, interactive: bool) -> Result<Self, AppError> {
		let tty = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();

		if interactive && !tty {
			return Err(
				AppError::InvalidInput("this command isn't run in a terminal".to_string())
					.for_flag("--interactive"),
			);
		}

		Ok(Self {
			state,
			output,
			tty,
			interactive,
		})
	}

	/// Whether the command may prompt: it's run in a terminal, and either
	/// `--interactive` was given or it prints text and isn't in CI
	pub fn interactable(&self) -> bool {
		self.tty &&
			(self.interactive ||
				matches!(self.output, OutputType::Text) &&
					!std::env::var("CI")
						.is_ok_and(|ci| !ci.is_empty() && ci != "false" && ci != "0"))
	}

	/// Confirms an action, unless the command's confirmation flag was given
	pub fn confirm(&self, question: &str, confirmation: &Confirmation) -> Result<(), AppError> {
		let Confirmation { given, flag } = confirmation;

		if *given {
			return Ok(());
		}

		if !self.interactable() {
			return Err(AppError::ConfirmationRequired {
				flag: flag.to_string(),
			});
		}

		if Confirm::new(question).with_default(false).prompt()? {
			Ok(())
		} else {
			Err(AppError::Aborted)
		}
	}

	/// Asks a yes or no question, taking `default` when the command can't
	/// prompt
	pub fn ask(&self, question: &str, default: bool) -> Result<bool, AppError> {
		if !self.interactable() {
			return Ok(default);
		}

		Ok(Confirm::new(question).with_default(default).prompt()?)
	}
}

impl Context for LocalContext {
	type Flags = NoFlags;

	async fn build(flags: Self::Flags, local: LocalContext) -> Result<Self, AppError> {
		let NoFlags {} = flags;

		Ok(local)
	}
}
