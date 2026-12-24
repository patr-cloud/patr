use crossterm::{
	cursor::MoveToPreviousLine,
	terminal::{Clear, ClearType},
};
use inquire::{InquireError, Select, Text};

use super::Input;
use crate::prelude::*;

/// The row of a picker that asks what to search for
const SEARCH: &str = "🔍 Search...";
/// The row of a picker that loads the next page
const LOAD_MORE: &str = "Load more...";
/// The row of a picker that goes back to the question it was opened from
const BACK: &str = "Back";

/// Finds what a name or ID given on the command line points at. An ID is
/// taken as it is, and a name has to match exactly one in `scope`.
pub async fn resolve<T>(ctx: &T::Context, scope: &T::Scope, given: &str) -> Result<T::Id, AppError>
where
	T: Searchable,
{
	if let Ok(id) = given.parse::<T::Id>() {
		return Ok(id);
	}

	let mut matches = Vec::new();
	let mut loaded = 0;
	let mut page = 0;

	loop {
		let Page { items, total } = T::page(ctx, scope, given, page).await?;

		if items.is_empty() {
			break;
		}

		loaded += items.len();
		matches.extend(
			items
				.into_iter()
				.filter(|(_, item)| item.name() == given)
				.map(|(id, _)| id),
		);

		if loaded >= total {
			break;
		}

		page += 1;
	}

	let mut matches = matches.into_iter();

	match (matches.next(), matches.next()) {
		(Some(id), None) => Ok(id),
		(None, _) => Err(AppError::NotFound {
			kind: T::KIND.to_string(),
			name: given.to_string(),
		}),
		(Some(_), Some(_)) => Err(AppError::InvalidInput(format!(
			"more than one {} is named `{given}`, pass its ID instead",
			T::KIND
		))),
	}
}

/// Asks for one in `scope` to be picked for an input, from a list which
/// loads a page at a time and can be searched. It says whether one was
/// picked: with `back`, the list can be left without picking.
pub async fn search<T>(
	ctx: &T::Context,
	scope: &T::Scope,
	description: &str,
	input: &mut Input<T::Id>,
	back: bool,
) -> Result<bool, AppError>
where
	T: Searchable,
{
	let mut query = String::new();
	let mut items = Vec::new();
	let mut page = 0;

	loop {
		let Page {
			items: loaded,
			total,
		} = T::page(ctx, scope, &query, page).await?;

		let cursor = items.len();
		let more = !loaded.is_empty() && cursor + loaded.len() < total;
		items.extend(loaded);

		if items.is_empty() && query.is_empty() {
			return Err(AppError::InvalidInput(format!(
				"there is no {} to pick from",
				T::KIND
			)));
		}

		let mut options = vec![SEARCH.to_string()];
		options.extend(items.iter().map(|(_, item)| item.label()));
		if more {
			options.push(LOAD_MORE.to_string());
		}
		if back {
			options.push(BACK.to_string());
		}

		let no_match = format!("No {} matches `{query}`", T::KIND);
		let mut select = Select::new(description, options)
			.without_filtering()
			.with_starting_cursor((cursor + 1).min(items.len()));
		if items.is_empty() {
			select = select.with_help_message(&no_match);
		}

		let index = match select.raw_prompt() {
			Err(InquireError::OperationCanceled) if back => return Ok(false),
			choice => choice?.index,
		};

		if (1..=items.len()).contains(&index) {
			let (id, item) = items.swap_remove(index - 1);
			input.set_labelled(id, item.label());

			return Ok(true);
		}

		erase_line();

		if index == 0 {
			if let Some(searched) = Text::new("Search").prompt_skippable()? {
				query = searched;
			}

			erase_line();
			items.clear();
			page = 0;
		} else if more && index == items.len() + 1 {
			page += 1;
		} else {
			return Ok(false);
		}
	}
}

/// Erases the line a prompt leaves behind once it is answered
fn erase_line() {
	let _ = crossterm::execute!(
		std::io::stderr(),
		MoveToPreviousLine(1),
		Clear(ClearType::CurrentLine)
	);
}
