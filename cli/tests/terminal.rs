//! Runs `patr` on a terminal of its own, which is where it asks for what it
//! wasn't given.
//!
//! A command only asks when its stdin and stderr are a terminal, so one run
//! inside the test's own process never does. These run the binary on a
//! pseudo-terminal instead, wait for each question to be shown, and type the
//! answer. What the command then sends reaches the stub API as it does from
//! any other test.

use std::{process::Command, time::Duration};

use cli::prelude::*;
use expectrl::{Eof, Expect, session::OsSession};
use tempfile::TempDir;

/// How long a command gets to show what a test waits for.
const TIMEOUT: Duration = Duration::from_secs(15);
/// The size of the terminal.
const COLUMNS: u16 = 240;
const ROWS: u16 = 60;

/// A key that a test presses.
#[derive(Clone, Copy)]
pub enum Key {
	Enter,
	Up,
	Down,
	Space,
	Escape,
}

impl Key {
	/// What a terminal sends for the key
	fn sequence(self) -> &'static str {
		match self {
			Self::Enter => "\r",
			Self::Up => "\u{1b}[A",
			Self::Down => "\u{1b}[B",
			Self::Space => " ",
			Self::Escape => "\u{1b}",
		}
	}
}

/// `patr`, running on a terminal.
pub struct Terminal {
	session: OsSession,
	/// What it has shown up to the last thing a test waited for, for the
	/// message of a wait that fails
	shown: String,
	/// Its home directory, which holds its saved login and nothing of
	/// whoever runs the suite
	home: TempDir,
}

impl Terminal {
	/// Run `patr <argv>` on a terminal, with `state` as its saved login.
	pub fn run(state: AppState, argv: &[&str]) -> Self {
		let home = tempfile::tempdir().expect("failed to create a home directory");
		let state_path = home.path().join("cli.json");

		std::fs::write(
			&state_path,
			serde_json::to_string(&state).expect("failed to serialize the CLI state"),
		)
		.expect("failed to write the CLI state");

		let mut command = Command::new(env!("CARGO_BIN_EXE_patr"));
		command
			.args(argv)
			.env("HOME", home.path())
			.env("CONFIG_PATH", &state_path)
			.env("TERM", "xterm-256color")
			.env("NO_COLOR", "1")
			.env_remove("CI")
			.env_remove("XDG_DATA_HOME")
			.env_remove("PATR_TOKEN")
			.env_remove("PATR_WORKSPACE")
			.env_remove("PATR_OUTPUT_TYPE")
			.env_remove("PATR_SERVER");

		let mut session = OsSession::spawn(command).expect("failed to run patr on a terminal");
		session.set_expect_timeout(Some(TIMEOUT));
		// A question that is longer than the terminal is wide is wrapped, and
		// a test waiting for it would never see it in one piece.
		session
			.get_process_mut()
			.set_window_size(COLUMNS, ROWS)
			.expect("failed to size the terminal");

		Self {
			session,
			shown: String::new(),
			home,
		}
	}

	/// The login it has saved, which is the one it was run with until it
	/// saves another.
	pub fn saved_state(&self) -> AppState {
		serde_json::from_slice(
			&std::fs::read(self.home.path().join("cli.json"))
				.expect("failed to read the CLI state"),
		)
		.expect("the saved state isn't a valid one")
	}

	/// Wait for `text` to be shown, which is how a test waits for a question
	/// before it answers.
	pub fn sees(&mut self, text: &str) -> &mut Self {
		match self.session.expect(text) {
			Ok(found) => {
				self.shown.push_str(&plain(found.before()));
				self.shown.push_str(text);
			}
			Err(error) => panic!(
				"`{text}` wasn't shown: {error}. Up to the last thing that was waited for, it \
				 showed:\n{}",
				self.shown
			),
		}

		self
	}

	/// Type `text`, without pressing Enter.
	pub fn types(&mut self, text: &str) -> &mut Self {
		self.session
			.send(text)
			.expect("failed to type into the terminal");

		self
	}

	/// Press `key`.
	pub fn presses(&mut self, key: Key) -> &mut Self {
		self.types(key.sequence())
	}

	/// Type `text` and press Enter.
	pub fn answers(&mut self, text: &str) -> &mut Self {
		self.types(text).presses(Key::Enter)
	}

	/// Wait for the command to end, and hand back what it showed since the
	/// last thing a test waited for, without the escape sequences that
	/// drew it.
	pub fn ends(&mut self) -> String {
		match self.session.expect(Eof) {
			Ok(found) => plain(found.as_bytes()),
			Err(error) => panic!(
				"the command didn't end: {error}. Up to the last thing that was waited for, it \
				 showed:\n{}",
				self.shown
			),
		}
	}
}

/// What a terminal showed as text, without the escape sequences and the
/// carriage returns that drew it.
fn plain(shown: &[u8]) -> String {
	sanitise(&String::from_utf8_lossy(shown))
}
