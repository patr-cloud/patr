use std::{fmt::Display, str::FromStr};

use inquire::{CustomType, validator::Validation};

use super::Input;
use crate::prelude::*;

/// A function that refuses values of an input, with the reason
pub type Validator<T> = fn(&T) -> Result<(), AppError>;

/// Asks for a number, starting from what the input holds, and says whether it
/// was answered. A number that `validate` refuses can't be entered.
pub fn number<T>(
	description: &str,
	input: &mut Input<T>,
	validate: Option<Validator<T>>,
) -> Result<bool, AppError>
where
	T: Clone + Display + FromStr + 'static,
{
	let mut prompt = CustomType::<T>::new(description).with_error_message("Enter a whole number");
	if let Some(value) = input.get() {
		prompt = prompt.with_default(value.clone());
	}
	if let Some(validate) = validate {
		prompt = prompt.with_validator(move |value: &T| {
			Ok(match validate(value) {
				Ok(()) => Validation::Valid,
				Err(error) => Validation::Invalid(error.into()),
			})
		});
	}

	let Some(value) = prompt.prompt_skippable()? else {
		return Ok(false);
	};

	input.set(value);

	Ok(true)
}
