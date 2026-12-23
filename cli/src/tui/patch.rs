use std::{
	collections::{BTreeMap, BTreeSet},
	fmt::Display,
	ops::Deref,
	path::PathBuf,
	str::FromStr,
};

use super::{Input, Row};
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

/// The input of a [`MapPatch`] while it is being filled in: the map the form
/// shows, and what has changed in it so far.
///
/// `#[derive(Command)]` makes one for each `map` field that is a
/// [`MapPatch`], and it is what `prepare` sees for that field.
#[derive(Debug, Clone)]
pub struct MapPatchInput<K, V> {
	/// The map as the form shows it
	shown: Input<BTreeMap<K, V>>,
	/// The entries to set
	set: BTreeMap<K, V>,
	/// The keys to remove
	remove: BTreeSet<K>,
	/// The keys the map holds now whose values the form doesn't show, each
	/// with what it is shown as in place of one. The patch leaves them as
	/// they are.
	current: BTreeMap<K, String>,
	/// Whether either of its flags was given on the command line
	given: bool,
}

impl<K, V> MapPatchInput<K, V>
where
	K: Clone + Display + Ord,
	V: Clone + PartialEq,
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

		Ok(Self {
			shown: Input::new((!set.is_empty()).then(|| set.clone())),
			given: !set.is_empty() || !remove.is_empty(),
			set,
			remove,
			current: BTreeMap::new(),
		})
	}

	/// Whether either of its flags was given on the command line
	pub fn is_given(&self) -> bool {
		self.given
	}

	/// The map as the form shows it
	pub fn shown(&self) -> &Input<BTreeMap<K, V>> {
		&self.shown
	}

	/// Shows the current map on the form, below what the patch holds: a key
	/// it removes is left out, and an entry it sets stays as it sets it. The
	/// patch itself stays as it is.
	pub fn fill(&mut self, mut current: BTreeMap<K, V>) {
		current.retain(|key, _| !self.remove.contains(key));
		current.extend(self.set.clone());

		self.shown.set(current);
	}

	/// Sets the map the form shows, over whatever it showed. The entries that
	/// are new or changed are set by the patch, and the keys that are gone
	/// are removed by it.
	pub fn set(&mut self, entries: BTreeMap<K, V>) {
		let shown = self.shown.get().cloned().unwrap_or_default();

		for key in shown.keys().filter(|key| !entries.contains_key(*key)) {
			self.set.remove(key);
			self.remove.insert(key.clone());
		}

		for (key, value) in &entries {
			if shown.get(key) != Some(value) {
				self.remove.remove(key);
				self.current.remove(key);
				self.set.insert(key.clone(), value.clone());
			}
		}

		self.shown.set(entries);
	}

	/// Shows entries the map holds now on the form whose values it can't
	/// show, such as a file that isn't on this machine or a secret: each is
	/// its key with what to show it as, and is listed as `KEY (current
	/// file)`. A key the patch removes or sets is left out. The patch leaves
	/// such an entry as it is unless it is removed or set on the form.
	pub fn fill_current(&mut self, entries: impl IntoIterator<Item = (K, String)>) {
		self.current = entries
			.into_iter()
			.filter(|(key, _)| !self.remove.contains(key) && !self.set.contains_key(key))
			.collect();
	}

	/// The entries the form lists, in the order of their keys: each with the
	/// value it is shown by, or none for one [`Self::fill_current`] gave
	fn listed(&self) -> BTreeMap<&K, Option<&V>> {
		self.current
			.keys()
			.map(|key| (key, None))
			.chain(
				self.shown
					.get()
					.into_iter()
					.flatten()
					.map(|(key, value)| (key, Some(value))),
			)
			.collect()
	}

	/// The patch: what the flags gave, with what was changed on the form
	pub fn finish(self) -> MapPatch<K, V> {
		let Self { set, remove, .. } = self;

		MapPatch { set, remove }
	}
}

/// Builds the row of a patch of a map on the form, with its entries nested
/// under it in the order of their keys: the ones that are set as `show`
/// writes them, and the ones the map holds now that aren't shown by their
/// value as their key and what they are
fn patch_row<K, V>(
	flag: &'static str,
	description: &'static str,
	input: &MapPatchInput<K, V>,
	show: impl Fn(&K, &V) -> String,
) -> Row
where
	K: Clone + Display + Ord,
	V: Clone + PartialEq,
{
	super::map::row(
		flag,
		description,
		input.listed().into_iter().map(|(key, value)| match value {
			Some(value) => show(key, value),
			None => format!(
				"{key} ({})",
				input.current.get(key).map_or("", String::as_str)
			),
		}),
	)
}

/// Asks for a change to a patch of a map, and says whether it changed.
/// `child` is the row nested under the map's own that was picked, if it was
/// one of those, counted as [`patch_row`] lists them. The row of an entry the
/// map holds now that isn't shown by its value asks whether to remove it.
/// Every other row asks what `edit` does of the entries that are set, and a
/// key that is added over one the map holds now replaces it.
fn patch_edit<K, V>(
	input: &mut MapPatchInput<K, V>,
	child: Option<usize>,
	edit: impl FnOnce(&mut Input<BTreeMap<K, V>>, Option<usize>) -> Result<bool, AppError>,
) -> Result<bool, AppError>
where
	K: Clone + Display + Ord,
	V: Clone + PartialEq,
{
	let key = child.and_then(|child| input.listed().into_keys().nth(child).cloned());

	if let Some(key) = &key &&
		input.current.contains_key(key)
	{
		let mut remove = Input::new(None);

		if !super::flag(&format!("Remove `{key}`?"), &mut remove)? || remove.get() != Some(&true) {
			return Ok(false);
		}

		input.current.remove(key);
		input.remove.insert(key.clone());

		return Ok(true);
	}

	let mut shown = input.shown.clone();
	let child = key.and_then(|key| shown.get()?.keys().position(|existing| *existing == key));

	if !edit(&mut shown, child)? {
		return Ok(false);
	}

	input.set(shown.into_value().unwrap_or_default());

	Ok(true)
}

/// Builds the row of a patch of a map on the form, with its entries nested
/// under it: the ones that are set written as they are on the command line,
/// and the ones [`MapPatchInput::fill_current`] gave as their key and what
/// they are.
///
/// `#[derive(Command)]` calls it each time the form is drawn.
pub fn map_patch_row<K, V>(
	flag: &'static str,
	description: &'static str,
	input: &MapPatchInput<K, V>,
	separator: char,
) -> Row
where
	K: Clone + Display + Ord,
	V: Clone + Display + PartialEq,
{
	patch_row(flag, description, input, |key, value| {
		format!("{key}{separator}{value}")
	})
}

/// Builds the row of a patch of a map of paths on the form, as
/// [`map_patch_row`] does.
///
/// `#[derive(Command)]` calls it each time the form is drawn.
pub fn file_map_patch_row<K>(
	flag: &'static str,
	description: &'static str,
	input: &MapPatchInput<K, PathBuf>,
	separator: char,
) -> Row
where
	K: Clone + Display + Ord,
{
	patch_row(flag, description, input, |key, path| {
		format!("{key}{separator}{}", path.display())
	})
}

/// Asks for a change to a patch of a map, and says whether it changed.
///
/// `#[derive(Command)]` calls it when one of the map's rows is picked on the
/// form. `child` is the row nested under the map's own that was picked, if it
/// was one of those, counted as [`map_patch_row`] lists them. The row of an
/// entry [`MapPatchInput::fill_current`] gave asks whether to remove it.
/// Every other row asks what [`map`](super::map) does, and a key that is
/// added over one of those entries replaces it.
pub fn map_patch<K, V>(
	description: &str,
	input: &mut MapPatchInput<K, V>,
	separator: char,
	child: Option<usize>,
) -> Result<bool, AppError>
where
	K: Clone + Display + FromStr + Ord,
	K::Err: Display,
	V: Clone + FromStr + PartialEq,
	V::Err: Display,
{
	patch_edit(input, child, |shown, child| {
		super::map(description, shown, separator, child)
	})
}

/// Asks for a change to a patch of a map of paths, and says whether it
/// changed, as [`map_patch`] does with what [`file_map`](super::file_map)
/// asks.
///
/// `#[derive(Command)]` calls it when one of the map's rows is picked on the
/// form.
pub fn file_map_patch<K>(
	description: &str,
	input: &mut MapPatchInput<K, PathBuf>,
	child: Option<usize>,
) -> Result<bool, AppError>
where
	K: Clone + Display + FromStr + Ord,
	K::Err: Display,
{
	patch_edit(input, child, |shown, child| {
		super::file_map(description, shown, child)
	})
}

/// Asks whether to unset the value that `flag` is set to, for a [`Patch`] of
/// a kind whose own prompt can't leave it without one. It gives nothing when
/// the question isn't answered.
///
/// `#[derive(Command)]` calls it before that prompt, when the row of such a
/// patch is picked on the form while it holds a value.
pub fn unset(flag: &str) -> Result<Option<bool>, AppError> {
	let mut unset = Input::new(None);

	if !super::flag(&format!("Unset {flag}?"), &mut unset)? {
		return Ok(None);
	}

	Ok(unset.into_value())
}

/// The input of a [`ListPatch`] while it is being filled in: the list the
/// form shows, and what has changed in it so far.
///
/// `#[derive(Command)]` makes one for each `list` field that is a
/// [`ListPatch`], and it is what `prepare` sees for that field. A list of
/// text holds its items, and a list of `search` holds each ID with what it is
/// shown as, which two items are never told apart by.
#[derive(Debug, Clone)]
pub struct ListPatchInput<T> {
	/// The list as the form shows it
	shown: Input<Vec<T>>,
	/// The items to add
	add: Vec<T>,
	/// The items to remove
	remove: Vec<T>,
	/// Whether two items are the same one
	same: fn(&T, &T) -> bool,
	/// Whether either of its flags was given on the command line
	given: bool,
}

impl<T> ListPatchInput<T>
where
	T: Clone,
{
	/// Creates the input from what `flag` added and what `remove_flag`
	/// removed on the command line. An item that both were given is refused,
	/// by its `name`.
	fn new(
		add: Option<Vec<T>>,
		remove: Option<Vec<T>>,
		same: fn(&T, &T) -> bool,
		name: fn(&T) -> &str,
		flag: &str,
		remove_flag: &str,
	) -> Result<Self, AppError> {
		let remove = remove.unwrap_or_default();

		if let Some(item) = add
			.iter()
			.flatten()
			.find(|item| remove.iter().any(|removed| same(removed, item)))
		{
			return Err(AppError::InvalidInput(format!(
				"`{}` is given to both {flag} and {remove_flag}",
				name(item)
			)));
		}

		Ok(Self {
			given: add.is_some() || !remove.is_empty(),
			add: add.clone().unwrap_or_default(),
			shown: Input::new(add),
			remove,
			same,
		})
	}

	/// Whether either of its flags was given on the command line
	pub fn is_given(&self) -> bool {
		self.given
	}

	/// The list as the form shows it
	pub fn shown(&self) -> &Input<Vec<T>> {
		&self.shown
	}

	/// Shows `items` on the form. A list without an item is left without a
	/// value, as a list that isn't a patch is.
	fn show(&mut self, items: Vec<T>) {
		if items.is_empty() {
			self.shown.clear();
		} else {
			self.shown.set(items);
		}
	}

	/// Shows the current list on the form, below what the patch holds: an
	/// item it removes is left out, and the items it adds that aren't there
	/// yet come after it. The patch itself stays as it is.
	pub fn fill(&mut self, mut current: Vec<T>) {
		let same = self.same;

		current.retain(|item| !self.remove.iter().any(|removed| same(removed, item)));

		for item in &self.add {
			if !current.iter().any(|existing| same(existing, item)) {
				current.push(item.clone());
			}
		}

		self.show(current);
	}

	/// Sets the list the form shows, over whatever it showed. The items that
	/// are new are added by the patch, and the ones that are gone are removed
	/// by it.
	pub fn set(&mut self, items: Vec<T>) {
		let same = self.same;
		let shown = self.shown.get().cloned().unwrap_or_default();

		for item in &shown {
			if !items.iter().any(|kept| same(kept, item)) {
				self.add.retain(|added| !same(added, item));

				if !self.remove.iter().any(|removed| same(removed, item)) {
					self.remove.push(item.clone());
				}
			}
		}

		for item in &items {
			if !shown.iter().any(|existing| same(existing, item)) {
				self.remove.retain(|removed| !same(removed, item));
				self.add.push(item.clone());
			}
		}

		self.show(items);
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

	/// The patch: what the flags gave, with what was changed on the form
	pub fn finish(self) -> ListPatch<String> {
		let Self { add, remove, .. } = self;

		ListPatch { add, remove }
	}
}

impl<I> ListPatchInput<(I, String)>
where
	I: Clone + PartialEq,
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

	/// The patch, by ID: what the flags gave, with what was changed on the
	/// form
	pub fn finish(self) -> ListPatch<I> {
		let Self { add, remove, .. } = self;

		ListPatch {
			add: add.into_iter().map(|(id, _)| id).collect(),
			remove: remove.into_iter().map(|(id, _)| id).collect(),
		}
	}
}

/// The input of a [`Patch`] while it is being filled in: what it is a patch
/// of, and whether that is a change. `I` is the [`Input`] of a value, or the
/// inputs of the fields of a struct.
///
/// `#[derive(Command)]` makes one for each field that is a [`Patch`], and it
/// is what `prepare` sees for that field. It derefs to `I`, to read it.
#[derive(Clone)]
pub struct PatchInput<I> {
	/// The input of the value, or the inputs of the struct's fields
	fields: I,
	/// Whether the flag that clears it was given on the command line
	clear: bool,
	/// Whether any of its flags was given on the command line
	given: bool,
	/// Whether the fields are a change, and not what `prepare` filled in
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
			clear,
			given: set || clear,
			changed: set || clear,
		})
	}

	/// Whether any of its flags was given on the command line
	pub fn is_given(&self) -> bool {
		self.given
	}

	/// Fills the current value in, below what the flags gave: `fill` is
	/// handed the input, or the inputs of the fields, to `fill` each, unless
	/// the flag that clears it was given. It doesn't make them a change.
	pub fn fill(&mut self, fill: impl FnOnce(&mut I)) {
		if !self.clear {
			fill(&mut self.fields);
		}
	}

	/// Sets the input, or the inputs of the fields, over whatever they were,
	/// as a change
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
