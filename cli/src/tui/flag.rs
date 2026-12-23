use inquire::Confirm;

use super::Input;
use crate::prelude::*;

/// Asks a yes or no question, starting from what the input holds, and says
/// whether it was answered
pub fn flag(description: &str, input: &mut Input<bool>) -> Result<bool, AppError> {
	let Some(value) = Confirm::new(description)
		.with_default(input.get().copied().unwrap_or_default())
		.prompt_skippable()?
	else {
		return Ok(false);
	};

	input.set(value);

	Ok(true)
}

/// Flips a switch, and says that it changed.
///
/// `#[derive(Command)]` calls it when the row of a `flag` is picked on the
/// form, so that picking it is all it takes.
pub fn toggle(input: &mut Input<bool>) -> bool {
	input.set(!input.get().copied().unwrap_or_default());

	true
}
