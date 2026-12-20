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
