use super::Input;
use crate::prelude::*;

/// Reads everything the flag of a list of text was given on the command line,
/// which is one item or several each time. A list that was given no item has
/// no value.
///
/// `#[derive(Command)]` calls it once, when the command starts, to turn the
/// flag into the list's input. The flag is already split at its commas by
/// then.
pub fn parse_items(given: Vec<String>) -> Option<Vec<String>> {
	let mut items = Vec::new();

	for item in given {
		let item = item.trim();

		if !item.is_empty() && !items.iter().any(|existing| existing == item) {
			items.push(item.to_string());
		}
	}

	(!items.is_empty()).then_some(items)
}

/// Finds what everything the flag of a list of `search` was given on the
/// command line points at. Each item is a name or an ID, looked up the way a
/// `search` of its own is, and is kept with what it was given as, which is
/// what it is shown as. A list that was given no item has no value.
///
/// `#[derive(Command)]` calls it once, when the command starts, to turn the
/// flag into the list's input. The flag is already split at its commas by
/// then.
pub async fn resolve_items<T>(
	ctx: &T::Context,
	given: Vec<String>,
) -> Result<Option<Vec<(T::Id, String)>>, AppError>
where
	T: Searchable<Scope = ()>,
	T::Id: PartialEq,
{
	let mut items = Vec::<(T::Id, String)>::new();

	for item in given {
		let item = item.trim();

		if item.is_empty() {
			continue;
		}

		let id = super::resolve::<T>(ctx, &(), item).await?;

		if !items.iter().any(|(existing, _)| *existing == id) {
			items.push((id, item.to_string()));
		}
	}

	Ok((!items.is_empty()).then_some(items))
}

/// Asks for the first item of a list of text, and says whether it was
/// answered.
///
/// `#[derive(Command)]` calls it for a required list that has no item.
pub fn text_list(description: &str, input: &mut Input<Vec<String>>) -> Result<bool, AppError> {
	let mut added = Input::new(None);
	super::text(description, &mut added)?;

	let Some(added) = added.into_value() else {
		return Ok(false);
	};

	input.set(vec![added]);

	Ok(true)
}

/// Asks for the first item of a list of `search`, picked from the list a
/// `search` is picked from, and says whether one was picked.
///
/// `#[derive(Command)]` calls it for a required list that has no item.
pub async fn search_list<T>(
	ctx: &T::Context,
	description: &str,
	input: &mut Input<Vec<(T::Id, String)>>,
) -> Result<bool, AppError>
where
	T: Searchable<Scope = ()>,
	T::Id: ToString,
{
	let mut picked = Input::new(None);

	if !super::search::<T>(ctx, &(), description, &mut picked, false).await? {
		return Ok(false);
	}

	let label = picked.shown().unwrap_or_default();
	let Some(id) = picked.into_value() else {
		return Ok(false);
	};

	input.set(vec![(id, label)]);

	Ok(true)
}
