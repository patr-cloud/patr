use std::str::FromStr;

use crate::prelude::*;

/// Something a command can be pointed at by name or ID, or that can be picked
/// from a list
pub trait Searchable: Sized {
	/// The context needed to list them
	type Context;
	/// What one is identified by. Input that parses as one is used as it is.
	type Id: FromStr;
	/// What narrows them down to the ones that can be picked, such as the
	/// repository of an image. It is `()` when nothing does.
	type Scope;

	/// What one is called in an error
	const KIND: &'static str;

	/// Lists one page of the ones in `scope` matching `query`, with pages
	/// counted from zero. An empty `query` matches all of them.
	fn page(
		ctx: &Self::Context,
		scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> impl Future<Output = Result<Page<Self>, AppError>>;

	/// The name it is shown as, and looked up by
	fn name(&self) -> &str;

	/// What it is shown as in a list, which is its name unless there is more
	/// to tell them apart by
	fn label(&self) -> String {
		self.name().to_string()
	}
}

/// One page of a [`Searchable`]
pub struct Page<T>
where
	T: Searchable,
{
	/// The items on the page, each with its ID
	pub items: Vec<(T::Id, T)>,
	/// How many items there are across every page
	pub total: usize,
}
