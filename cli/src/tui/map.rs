use std::{collections::BTreeMap, fmt::Display, str::FromStr};

use crate::prelude::*;

/// Parses one entry of a map, which is written as its key and its value with
/// `separator` between them, such as `KEY=VALUE` or `8080:http`. An entry
/// that isn't written that way is left out of the error, since it may hold a
/// secret.
fn parse_entry<K, V>(given: &str, separator: char) -> Result<(K, V), AppError>
where
	K: FromStr,
	K::Err: Display,
	V: FromStr,
	V::Err: Display,
{
	let Some((key, value)) = given
		.split_once(separator)
		.filter(|(key, _)| !key.is_empty())
	else {
		return Err(AppError::InvalidInput(format!(
			"it isn't written as KEY{separator}VALUE"
		)));
	};

	Ok((
		key.parse::<K>()
			.map_err(|error| AppError::InvalidInput(format!("`{key}`: {error}")))?,
		value
			.parse::<V>()
			.map_err(|error| AppError::InvalidInput(format!("`{value}`: {error}")))?,
	))
}

/// Parses everything a map's flag was given on the command line, which is one
/// entry each time. A map whose flag wasn't given has no value. When there
/// are several, an error says which one it is about, by its place.
///
/// `#[derive(Command)]` calls it once, when the command starts, to turn the
/// flag into the map's input.
pub fn parse_entries<K, V>(
	given: Vec<String>,
	separator: char,
) -> Result<Option<BTreeMap<K, V>>, AppError>
where
	K: FromStr + Ord,
	K::Err: Display,
	V: FromStr,
	V::Err: Display,
{
	if given.is_empty() {
		return Ok(None);
	}

	let count = given.len();

	given
		.iter()
		.enumerate()
		.map(|(index, given)| {
			parse_entry(given, separator).map_err(|error| match error {
				AppError::InvalidInput(message) if count > 1 => {
					AppError::InvalidInput(format!("entry {} of {count}: {message}", index + 1))
				}
				error => error,
			})
		})
		.collect::<Result<BTreeMap<_, _>, _>>()
		.map(Some)
}
