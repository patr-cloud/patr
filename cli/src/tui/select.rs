use std::fmt::{self, Display, Formatter};

use clap::ValueEnum;
use inquire::Select;

use super::Input;
use crate::prelude::*;

/// One of the choices of a [`ValueEnum`], listed by the name its flag takes
struct Choice<T> {
	/// The choice
	value: T,
	/// What it is listed as
	name: String,
}

impl<T> Display for Choice<T> {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.name)
	}
}

/// Asks for one of the choices of `T` to be picked, starting from the one the
/// input holds, and says whether one was picked
pub fn select<T>(description: &str, input: &mut Input<T>) -> Result<bool, AppError>
where
	T: ValueEnum,
{
	let choices = T::value_variants()
		.iter()
		.filter_map(|choice| {
			Some(Choice {
				name: choice.to_possible_value()?.get_name().to_string(),
				value: choice.clone(),
			})
		})
		.collect::<Vec<_>>();
	let cursor = input
		.get()
		.and_then(T::to_possible_value)
		.and_then(|current| {
			choices
				.iter()
				.position(|choice| choice.name == current.get_name())
		})
		.unwrap_or_default();

	let Some(picked) = Select::new(description, choices)
		.without_filtering()
		.with_starting_cursor(cursor)
		.prompt_skippable()?
	else {
		return Ok(false);
	};

	input.set(picked.value);

	Ok(true)
}
