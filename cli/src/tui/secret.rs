use inquire::Password;

use super::Input;
use crate::prelude::*;

/// Asks for a secret, which isn't shown as it is typed, and says whether it
/// was answered. An empty line leaves the input unset.
pub fn secret(description: &str, input: &mut Input<String>) -> Result<bool, AppError> {
	let Some(value) = Password::new(description)
		.without_confirmation()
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
