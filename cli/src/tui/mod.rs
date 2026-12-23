/// A path
mod file;
/// A switch that is either given or not
mod flag;
/// The form a command's inputs are filled in on
mod form;
/// A value that is one of several variants, each with its own inputs
mod group;
/// Any number of items
mod list;
/// Keys with a value each
mod map;
/// A number
mod number;
/// A change to a map, a list or a value that can be unset
mod patch;
/// Looking up and picking a [`Searchable`]
mod search;
/// What can be looked up by name or ID, or picked from a list
mod searchable;
/// A line of text that is never shown
mod secret;
/// One of a fixed list of choices
mod select;
/// A line of text
mod text;
/// A value that is a few inputs taken together
mod tui_struct;

pub use self::{
	file::*,
	flag::*,
	form::*,
	group::*,
	list::*,
	map::*,
	number::*,
	patch::*,
	search::*,
	searchable::*,
	secret::*,
	select::*,
	text::*,
	tui_struct::*,
};
