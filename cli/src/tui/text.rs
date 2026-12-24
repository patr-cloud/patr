use inquire::Text;

use super::Input;
use crate::prelude::*;

/// Asks for a line of text, starting from what the input holds, and says
/// whether it was answered. An empty line leaves the input unset.
pub fn text(description: &str, input: &mut Input<String>) -> Result<bool, AppError> {
	let Some(value) = Text::new(description)
		.with_initial_value(input.get().map(String::as_str).unwrap_or_default())
		.prompt_skippable()?
	else {
		return Ok(false);
	};

	if value.is_empty() {
		input.clear();
	} else {
		input.set(value);
	}

	Ok(true)
}
