use std::{
	collections::{BTreeMap, BTreeSet},
	fmt::Display,
	ops::Deref,
	str::FromStr,
};

use crate::prelude::*;

/// A change to a map: entries to set, and keys to remove
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapPatch<K, V> {
	/// The entries to set, each over whatever its key holds
	pub set: BTreeMap<K, V>,
	/// The keys to remove
	pub remove: BTreeSet<K>,
}

impl<K, V> MapPatch<K, V>
where
	K: Ord,
{
	/// Whether it changes nothing
	pub fn is_empty(&self) -> bool {
		self.set.is_empty() && self.remove.is_empty()
	}

	/// The current map with the keys removed and the entries set. The patch
	/// wins over what is there.
	pub fn merge(self, mut current: BTreeMap<K, V>) -> BTreeMap<K, V> {
		let Self { set, remove } = self;

		current.retain(|key, _| !remove.contains(key));
		current.extend(set);

		current
	}
}

/// A change to a list: items to add, and items to remove
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListPatch<T> {
	/// The items to add
	pub add: Vec<T>,
	/// The items to remove
	pub remove: Vec<T>,
}

impl<T> ListPatch<T>
where
	T: PartialEq,
{
	/// Whether it changes nothing
	pub fn is_empty(&self) -> bool {
		self.add.is_empty() && self.remove.is_empty()
	}

	/// The current list without the removed items, with the added ones that
	/// aren't there yet after it
	pub fn merge(self, mut current: Vec<T>) -> Vec<T> {
		let Self { add, remove } = self;

		current.retain(|item| !remove.contains(item));

		for item in add {
			if !current.contains(&item) {
				current.push(item);
			}
		}

		current
	}
}

/// A change to a value that can be unset
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Patch<T> {
	/// Leave the value as it is
	Keep,
	/// Set the value, over whatever it is
	Set(T),
	/// Unset the value
	Clear,
}

impl<T> Patch<T> {
	/// Whether it changes nothing
	pub fn is_keep(&self) -> bool {
		matches!(self, Self::Keep)
	}

	/// The same change, with the value it sets turned into another
	pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Patch<U> {
		match self {
			Self::Keep => Patch::Keep,
			Self::Set(value) => Patch::Set(f(value)),
			Self::Clear => Patch::Clear,
		}
	}

	/// The current value, replaced when the patch sets one and unset when it
	/// clears it
	pub fn merge(self, current: Option<T>) -> Option<T> {
		match self {
			Self::Keep => current,
			Self::Set(value) => Some(value),
			Self::Clear => None,
		}
	}
}

/// Parses everything the flag that removes keys from a map was given on the
/// command line, which is one key or several each time.
///
/// `#[derive(Command)]` calls it once, when the command starts, for a
/// [`MapPatch`]. The flag is already split at its commas by then.
pub fn parse_keys<K>(given: Vec<String>) -> Result<BTreeSet<K>, AppError>
where
	K: FromStr + Ord,
	K::Err: Display,
{
	given
		.iter()
		.map(|key| key.trim())
		.filter(|key| !key.is_empty())
		.map(|key| {
			key.parse::<K>()
				.map_err(|error| AppError::InvalidInput(format!("`{key}`: {error}")))
		})
		.collect()
}

/// The input of a [`MapPatch`] while a command is being filled in: what the
/// flags set and removed.
///
/// `#[derive(Command)]` makes one for each `map` field that is a
/// [`MapPatch`], and it is what `prepare` sees for that field.
#[derive(Debug, Clone)]
pub struct MapPatchInput<K, V> {
	/// The entries to set
	set: BTreeMap<K, V>,
	/// The keys to remove
	remove: BTreeSet<K>,
}

impl<K, V> MapPatchInput<K, V>
where
	K: Display + Ord,
{
	/// Creates the input from what `flag` set and what `remove_flag` removed
	/// on the command line. A key that both were given is refused.
	pub fn new(
		set: Option<BTreeMap<K, V>>,
		remove: BTreeSet<K>,
		flag: &str,
		remove_flag: &str,
	) -> Result<Self, AppError> {
		let set = set.unwrap_or_default();

		if let Some(key) = remove.iter().find(|key| set.contains_key(*key)) {
			return Err(AppError::InvalidInput(format!(
				"`{key}` is given to both {flag} and {remove_flag}"
			)));
		}

		Ok(Self { set, remove })
	}

	/// Whether either of its flags was given on the command line
	pub fn is_given(&self) -> bool {
		!self.set.is_empty() || !self.remove.is_empty()
	}

	/// The patch
	pub fn finish(self) -> MapPatch<K, V> {
		let Self { set, remove } = self;

		MapPatch { set, remove }
	}
}

/// The input of a [`ListPatch`] while a command is being filled in: what the
/// flags added and removed.
///
/// `#[derive(Command)]` makes one for each `list` field that is a
/// [`ListPatch`], and it is what `prepare` sees for that field. A list of
/// text holds its items, and a list of `search` holds each ID with what it is
/// shown as, which two items are never told apart by.
#[derive(Debug, Clone)]
pub struct ListPatchInput<T> {
	/// The items to add
	add: Vec<T>,
	/// The items to remove
	remove: Vec<T>,
}

impl<T> ListPatchInput<T> {
	/// Creates the input from what `flag` added and what `remove_flag`
	/// removed on the command line. An item that both were given, which
	/// `same` tells, is refused by its `name`.
	fn new(
		add: Option<Vec<T>>,
		remove: Option<Vec<T>>,
		same: fn(&T, &T) -> bool,
		name: fn(&T) -> &str,
		flag: &str,
		remove_flag: &str,
	) -> Result<Self, AppError> {
		let add = add.unwrap_or_default();
		let remove = remove.unwrap_or_default();

		if let Some(item) = add
			.iter()
			.find(|item| remove.iter().any(|removed| same(removed, item)))
		{
			return Err(AppError::InvalidInput(format!(
				"`{}` is given to both {flag} and {remove_flag}",
				name(item)
			)));
		}

		Ok(Self { add, remove })
	}

	/// Whether either of its flags was given on the command line
	pub fn is_given(&self) -> bool {
		!self.add.is_empty() || !self.remove.is_empty()
	}

	/// Sets what the patch adds and what it removes, over what the flags
	/// gave. A command that asks for the list itself hands the change over
	/// with it.
	pub fn set(&mut self, add: Vec<T>, remove: Vec<T>) {
		self.add = add;
		self.remove = remove;
	}
}

impl ListPatchInput<String> {
	/// Creates the input of a list of text from what `flag` added and what
	/// `remove_flag` removed on the command line. An item that both were
	/// given is refused.
	pub fn text(
		add: Option<Vec<String>>,
		remove: Option<Vec<String>>,
		flag: &str,
		remove_flag: &str,
	) -> Result<Self, AppError> {
		Self::new(
			add,
			remove,
			|one, other| one == other,
			String::as_str,
			flag,
			remove_flag,
		)
	}

	/// The patch
	pub fn finish(self) -> ListPatch<String> {
		let Self { add, remove } = self;

		ListPatch { add, remove }
	}
}

impl<I> ListPatchInput<(I, String)>
where
	I: PartialEq,
{
	/// Creates the input of a list of `search` from what `flag` added and
	/// what `remove_flag` removed on the command line. An item that both
	/// were given is refused.
	pub fn search(
		add: Option<Vec<(I, String)>>,
		remove: Option<Vec<(I, String)>>,
		flag: &str,
		remove_flag: &str,
	) -> Result<Self, AppError> {
		Self::new(
			add,
			remove,
			|(one, _), (other, _)| one == other,
			|(_, label)| label.as_str(),
			flag,
			remove_flag,
		)
	}

	/// The patch, by ID
	pub fn finish(self) -> ListPatch<I> {
		let Self { add, remove } = self;

		ListPatch {
			add: add.into_iter().map(|(id, _)| id).collect(),
			remove: remove.into_iter().map(|(id, _)| id).collect(),
		}
	}
}

/// The input of a [`Patch`] while a command is being filled in: what it is a
/// patch of, and whether that is a change. `I` is the [`Input`](super::Input)
/// of a value, or the inputs of the fields of a struct.
///
/// `#[derive(Command)]` makes one for each field that is a [`Patch`], and it
/// is what `prepare` sees for that field. It derefs to `I`, to read it.
#[derive(Clone)]
pub struct PatchInput<I> {
	/// The input of the value, or the inputs of the struct's fields
	fields: I,
	/// Whether any of its flags was given on the command line
	given: bool,
	/// Whether the fields are a change
	changed: bool,
}

impl<I> PatchInput<I> {
	/// Creates the input from what the command line gave, which is `set`
	/// when `flags` gave any of it, and from whether `clear_flag` was given.
	/// Both together are refused.
	pub fn new(
		fields: I,
		set: bool,
		clear: bool,
		flags: &str,
		clear_flag: &str,
	) -> Result<Self, AppError> {
		if set && clear {
			return Err(AppError::InvalidInput(format!(
				"{clear_flag} can't be given with {flags}"
			)));
		}

		Ok(Self {
			fields,
			given: set || clear,
			changed: set || clear,
		})
	}

	/// Whether any of its flags was given on the command line
	pub fn is_given(&self) -> bool {
		self.given
	}

	/// Sets the input, or the inputs of the fields, over whatever they were,
	/// as a change. A command that asks for the value itself hands it over
	/// with it.
	pub fn set(&mut self, fields: I) {
		self.fields = fields;
		self.changed = true;
	}

	/// The patch: nothing to change when the fields aren't a change, and
	/// otherwise what `finish` turns them into, which is set, or cleared when
	/// that is nothing
	pub fn finish<S>(
		self,
		finish: impl FnOnce(I) -> Result<Option<S>, AppError>,
	) -> Result<Patch<S>, AppError> {
		if !self.changed {
			return Ok(Patch::Keep);
		}

		Ok(match finish(self.fields)? {
			Some(value) => Patch::Set(value),
			None => Patch::Clear,
		})
	}
}

impl<I> Deref for PatchInput<I> {
	type Target = I;

	fn deref(&self) -> &Self::Target {
		&self.fields
	}
}
