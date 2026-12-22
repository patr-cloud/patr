use inquire::Confirm;

use super::{Input, Row};
use crate::prelude::*;

/// The row of a list that adds an item to it
const ADD: &str = "+ Add";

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
/// what the form shows it as. A list that was given no item has no value.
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

/// Builds the row of a list on the form from what its items are shown as. It
/// shows them with commas between them, and they are nested under it in the
/// order the list holds them, with a row after them that adds one. A
/// `required` list without an item is missing.
fn row<'a>(
	flag: &'static str,
	description: &'static str,
	labels: impl Iterator<Item = &'a str>,
	required: bool,
) -> Row {
	let labels = labels.collect::<Vec<_>>();

	let children = labels
		.iter()
		.copied()
		.chain([ADD])
		.map(|label| Row {
			flag: flag.to_string(),
			description: "",
			value: Some(label.to_string()),
			required: false,
			needs: None,
			children: Vec::new(),
		})
		.collect::<Vec<_>>();

	Row {
		flag: flag.to_string(),
		description,
		value: (!labels.is_empty()).then(|| labels.join(", ")),
		required,
		needs: None,
		children,
	}
}

/// Builds the row of a list of text on the form, with its items nested under
/// it.
///
/// `#[derive(Command)]` calls it each time the form is drawn.
pub fn text_list_row(
	flag: &'static str,
	description: &'static str,
	input: &Input<Vec<String>>,
	required: bool,
) -> Row {
	row(
		flag,
		description,
		input.get().into_iter().flatten().map(String::as_str),
		required,
	)
}

/// Builds the row of a list of `search` on the form, with its items nested
/// under it. An item picked on the form is shown as it was in the list it was
/// picked from, and one given on the command line as it was given.
///
/// `#[derive(Command)]` calls it each time the form is drawn.
pub fn search_list_row<I>(
	flag: &'static str,
	description: &'static str,
	input: &Input<Vec<(I, String)>>,
	required: bool,
) -> Row {
	row(
		flag,
		description,
		input
			.get()
			.into_iter()
			.flatten()
			.map(|(_, label)| label.as_str()),
		required,
	)
}

/// Sets a list to the items it holds after a change. A list without an item
/// is left without a value, which is what makes a required one missing.
fn set<T>(input: &mut Input<Vec<T>>, items: Vec<T>) {
	if items.is_empty() {
		input.clear();
	} else {
		input.set(items);
	}
}

/// Asks whether to remove the item of a list that is shown as `label`
fn remove(label: &str) -> Result<bool, AppError> {
	Ok(Confirm::new(&format!("Remove `{label}`?"))
		.with_default(false)
		.prompt_skippable()? ==
		Some(true))
}

/// Asks for a change to a list of text, and says whether it changed.
///
/// `#[derive(Command)]` calls it when one of the list's rows is picked on the
/// form, and when a required list is the only input missing, to ask for its
/// first item without the form. `child` is the row nested under the list's
/// own that was picked, if it was one of those, counted as [`text_list_row`]
/// lists them. The row of an
/// item asks whether to remove that item. The list's own row and the row that
/// adds one both ask for a line of text to add, unless the list already holds
/// it.
pub fn text_list(
	description: &str,
	input: &mut Input<Vec<String>>,
	child: Option<usize>,
) -> Result<bool, AppError> {
	let mut items = input.get().cloned().unwrap_or_default();

	if let Some(index) = child.filter(|child| *child < items.len()) {
		if !remove(&items[index])? {
			return Ok(false);
		}

		items.remove(index);
	} else {
		let mut added = Input::new(None);
		super::text(description, &mut added)?;

		let Some(added) = added.into_value() else {
			return Ok(false);
		};

		if items.contains(&added) {
			return Ok(false);
		}

		items.push(added);
	}

	set(input, items);

	Ok(true)
}

/// Asks for a change to a list of `search`, and says whether it changed.
///
/// `#[derive(Command)]` calls it when one of the list's rows is picked on the
/// form, and when a required list is the only input missing, to ask for its
/// first item without the form. `child` is the row nested under the list's
/// own that was picked, if it was one of those, counted as
/// [`search_list_row`] lists them. The row of an
/// item asks whether to remove that item. The list's own row and the row that
/// adds one both open the list a `search` is picked from, and add what is
/// picked unless the list already holds it. With `back`, that list can be
/// left without picking.
pub async fn search_list<T>(
	ctx: &T::Context,
	description: &str,
	input: &mut Input<Vec<(T::Id, String)>>,
	child: Option<usize>,
	back: bool,
) -> Result<bool, AppError>
where
	T: Searchable<Scope = ()>,
	T::Id: Clone + PartialEq + ToString,
{
	let mut items = input.get().cloned().unwrap_or_default();

	if let Some(index) = child.filter(|child| *child < items.len()) {
		if !remove(&items[index].1)? {
			return Ok(false);
		}

		items.remove(index);
	} else {
		let mut picked = Input::new(None);

		if !super::search::<T>(ctx, &(), description, &mut picked, back).await? {
			return Ok(false);
		}

		let label = picked.shown().unwrap_or_default();
		let Some(id) = picked.into_value() else {
			return Ok(false);
		};

		if items.iter().any(|(existing, _)| *existing == id) {
			return Ok(false);
		}

		items.push((id, label));
	}

	set(input, items);

	Ok(true)
}
