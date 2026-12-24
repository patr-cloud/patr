use std::path::PathBuf;

use inquire::{CustomUserError, Text};

use super::Input;
use crate::prelude::*;

/// Lists the paths that `given` could be completed to: the entries of the
/// directory it is written in whose names start with what comes after its last
/// `/`, in order, with a `/` after each directory. A directory that can't be
/// read has none.
///
/// [`file`] hands it to its prompt, which calls it each time what is typed
/// changes, and completes to the one that is picked when tab is pressed.
fn completions(given: &str) -> Result<Vec<String>, CustomUserError> {
	let (directory, prefix) = match given.rfind('/') {
		Some(slash) => given.split_at(slash + 1),
		None => ("", given),
	};

	let Ok(entries) = std::fs::read_dir(if directory.is_empty() { "." } else { directory }) else {
		return Ok(Vec::new());
	};

	let mut paths = entries
		.filter_map(Result::ok)
		.filter_map(|entry| {
			let name = entry.file_name().into_string().ok()?;

			if !name.starts_with(prefix) {
				return None;
			}

			Some(
				if entry.path().is_dir() {
					format!("{directory}{name}/")
				} else {
					format!("{directory}{name}")
				},
			)
		})
		.collect::<Vec<_>>();
	paths.sort();

	Ok(paths)
}

/// Asks for a path, starting from what the input holds and completing what is
/// typed to the paths that exist, and says whether it was answered. An empty
/// line leaves the input unset.
///
/// `#[derive(Command)]` calls it when the row of a `file` is picked on the
/// form, or when it is the only required input that is missing.
pub fn file(description: &str, input: &mut Input<PathBuf>) -> Result<bool, AppError> {
	let initial = input
		.get()
		.map(|path| path.display().to_string())
		.unwrap_or_default();

	let Some(value) = Text::new(description)
		.with_initial_value(&initial)
		.with_autocomplete(completions)
		.prompt_skippable()?
	else {
		return Ok(false);
	};

	if value.is_empty() {
		input.clear();
	} else {
		input.set(PathBuf::from(value));
	}

	Ok(true)
}
