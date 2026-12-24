use clap::ValueEnum;
use inquire::Select;

use super::Input;
use crate::prelude::*;

/// Asks for one of the choices of `T` to be picked, starting from the one the
/// input holds, and says whether one was picked
pub fn select<T>(description: &str, input: &mut Input<T>) -> Result<bool, AppError>
where
	T: ValueEnum,
{
	let choices = T::value_variants()
		.iter()
		.filter_map(|choice| Some((choice, choice.to_possible_value()?.get_name().to_string())))
		.collect::<Vec<_>>();
	let cursor = input
		.get()
		.and_then(T::to_possible_value)
		.and_then(|current| {
			choices
				.iter()
				.position(|(_, name)| name == current.get_name())
		})
		.unwrap_or_default();

	let Some(picked) = Select::new(
		description,
		choices.iter().map(|(_, name)| name.clone()).collect(),
	)
	.without_filtering()
	.with_starting_cursor(cursor)
	.raw_prompt_skippable()?
	else {
		return Ok(false);
	};

	input.set(choices[picked.index].0.clone());

	Ok(true)
}
