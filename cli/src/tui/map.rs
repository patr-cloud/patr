use std::{collections::BTreeMap, fmt::Display, path::PathBuf, str::FromStr};

use inquire::{Confirm, Text, validator::Validation};

use super::{Input, Row};
use crate::prelude::*;

/// The row of a map that adds an entry to it
const ADD: &str = "+ Add";

/// Parses one entry of a map, which is written as its key and its value with
/// `separator` between them, such as `KEY=VALUE` or `8080:http`. Both the
/// command line and the form read an entry with this. An entry that isn't
/// written that way is left out of the error, since it may hold a secret.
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

/// Builds the row of a map on the form from what its entries are shown as. It
/// says how many entries the map has, and its entries are nested under it in
/// the order the map holds them, with a row after them that adds one.
pub(super) fn row(
	flag: &'static str,
	description: &'static str,
	entries: impl Iterator<Item = String>,
) -> Row {
	let children = entries
		.chain([ADD.to_string()])
		.map(|label| Row {
			flag: flag.to_string(),
			description: "",
			value: Some(label),
			required: false,
			needs: None,
			children: Vec::new(),
		})
		.collect::<Vec<_>>();

	Row {
		flag: flag.to_string(),
		description,
		value: (children.len() > 1).then(|| format!("{} set", children.len() - 1)),
		required: false,
		needs: None,
		children,
	}
}

/// Builds the row of a map on the form, with its entries nested under it,
/// written as they are on the command line.
///
/// `#[derive(Command)]` calls it each time the form is drawn.
pub fn map_row<K, V>(
	flag: &'static str,
	description: &'static str,
	input: &Input<BTreeMap<K, V>>,
	separator: char,
) -> Row
where
	K: Display,
	V: Display,
{
	row(
		flag,
		description,
		input
			.get()
			.into_iter()
			.flatten()
			.map(|(key, value)| format!("{key}{separator}{value}")),
	)
}

/// Builds the row of a map of paths on the form, with its entries nested
/// under it, written as they are on the command line.
///
/// `#[derive(Command)]` calls it each time the form is drawn.
pub fn file_map_row<K>(
	flag: &'static str,
	description: &'static str,
	input: &Input<BTreeMap<K, PathBuf>>,
	separator: char,
) -> Row
where
	K: Display,
{
	row(
		flag,
		description,
		input
			.get()
			.into_iter()
			.flatten()
			.map(|(key, path)| format!("{key}{separator}{}", path.display())),
	)
}

/// Asks for a change to a map, and says whether it changed.
///
/// `#[derive(Command)]` calls it when one of the map's rows is picked on the
/// form. `child` is the row nested under the map's own that was picked, if it
/// was one of those, counted as [`map_row`] lists them. The row of an entry
/// asks whether to remove that entry. The map's own row and the row that adds
/// one both ask for an entry to add, which replaces any entry with its key.
pub fn map<K, V>(
	description: &str,
	input: &mut Input<BTreeMap<K, V>>,
	separator: char,
	child: Option<usize>,
) -> Result<bool, AppError>
where
	K: Clone + Display + FromStr + Ord,
	K::Err: Display,
	V: Clone + FromStr,
	V::Err: Display,
{
	let mut entries = input.get().cloned().unwrap_or_default();

	if let Some(key) = child.and_then(|child| entries.keys().nth(child).cloned()) {
		if Confirm::new(&format!("Remove `{key}`?"))
			.with_default(false)
			.prompt_skippable()? !=
			Some(true)
		{
			return Ok(false);
		}

		entries.remove(&key);
	} else {
		let help = format!("Written as KEY{separator}VALUE");
		let Some(given) = Text::new(description)
			.with_help_message(&help)
			.with_validator(|given: &str| {
				Ok(match parse_entry::<K, V>(given, separator) {
					Ok(_) => Validation::Valid,
					Err(error) => Validation::Invalid(error.into()),
				})
			})
			.prompt_skippable()?
		else {
			return Ok(false);
		};

		let (key, value) = parse_entry(&given, separator)?;
		entries.insert(key, value);
	}

	input.set(entries);

	Ok(true)
}

/// Asks for a change to a map of paths, and says whether it changed.
///
/// `#[derive(Command)]` calls it when one of the map's rows is picked on the
/// form. `child` is the row nested under the map's own that was picked, if it
/// was one of those, counted as [`file_map_row`] lists them. The row of an
/// entry asks whether to remove that entry. The map's own row and the row that
/// adds one both ask for a key and then for its path, as a `file` is asked
/// for, which replaces any entry with that key.
pub fn file_map<K>(
	description: &str,
	input: &mut Input<BTreeMap<K, PathBuf>>,
	child: Option<usize>,
) -> Result<bool, AppError>
where
	K: Clone + Display + FromStr + Ord,
	K::Err: Display,
{
	let mut entries = input.get().cloned().unwrap_or_default();

	if let Some(key) = child.and_then(|child| entries.keys().nth(child).cloned()) {
		if Confirm::new(&format!("Remove `{key}`?"))
			.with_default(false)
			.prompt_skippable()? !=
			Some(true)
		{
			return Ok(false);
		}

		entries.remove(&key);
	} else {
		let Some(given) = Text::new(description)
			.with_help_message("Enter the key. You'll pick its file next")
			.with_validator(|given: &str| {
				Ok(match given.parse::<K>() {
					Ok(_) if !given.is_empty() => Validation::Valid,
					Ok(_) => Validation::Invalid("Enter a key".into()),
					Err(error) => Validation::Invalid(error.to_string().into()),
				})
			})
			.prompt_skippable()?
		else {
			return Ok(false);
		};

		let key = given
			.parse::<K>()
			.map_err(|error| AppError::InvalidInput(format!("`{given}`: {error}")))?;
		let mut path = Input::new(entries.get(&key).cloned());

		if !super::file(&format!("{description}: {key}"), &mut path)? {
			return Ok(false);
		}

		let Some(path) = path.into_value() else {
			return Ok(false);
		};

		entries.insert(key, path);
	}

	input.set(entries);

	Ok(true)
}
