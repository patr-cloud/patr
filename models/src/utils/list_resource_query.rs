use std::fmt::Debug;

use preprocess::Preprocessable;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::{AddTuple, RequiresResponseHeaders};
use crate::{prelude::*, rbac::ResourceType};

/// A trait that represents a resource that can be listed. This is used to
/// define the fields that can be used to sort the resource in a paginated
/// request. The `FieldsList` associated type should be a type that can be used
/// to represent the fields that can be used to sort the resource. This is
/// typically an enum that contains the fields that can be used to sort the
/// resource.
pub trait ListableResource {
	/// The type that represents the fields that can be used to sort the
	/// resource in a paginated request. This is typically an enum that contains
	/// the fields that can be used to sort the resource.
	type FieldList: Debug + Clone + Serialize + DeserializeOwned + PartialEq + Eq + PartialOrd + Ord;

	/// The type that represents the search query that can be used to filter the
	/// resource in a paginated request. This is typically a struct that
	/// contains the fields that can be used to filter the resource.
	type SearchStruct: Debug
		+ IsEmpty
		+ ValidateSearch
		+ Clone
		+ Serialize
		+ DeserializeOwned
		+ PartialEq;
}

impl ListableResource for () {
	type FieldList = ();
	type SearchStruct = ();
}

/// A search struct whose text fields can be checked against the limits every
/// search value has (see [`validate_search_text`]). The `ListableResource`
/// derive implements this for the search struct it generates.
pub trait ValidateSearch {
	/// Checks every text field that is set with [`validate_search_text`].
	///
	/// # Errors
	/// Returns the first field's error, if any field fails.
	fn validate_search(&self) -> Result<(), preprocess::Error>;
}

impl ValidateSearch for () {
	fn validate_search(&self) -> Result<(), preprocess::Error> {
		Ok(())
	}
}

/// The longest search value, in characters, that a list request accepts. This
/// applies to the free-text `q` and to every per-field text filter.
pub const MAX_SEARCH_LENGTH: usize = 255;

/// Validates a search value: at most [`MAX_SEARCH_LENGTH`] characters, and no
/// control or format characters.
/// - A NUL byte can't be bound as Postgres text.
/// - Invisible format characters (e.g. bidi overrides) could reorder the search text the dashboard
///   echoes back from a shared link.
///
/// # Errors
/// Returns an error if the value is too long or has a control or format
/// character.
pub fn validate_search_text<T: AsRef<str>>(value: T) -> Result<T, preprocess::Error> {
	let text = value.as_ref();
	if text.chars().count() > MAX_SEARCH_LENGTH {
		return Err(preprocess::Error::new(format!(
			"must be at most {MAX_SEARCH_LENGTH} characters"
		)));
	}
	if text
		.chars()
		.any(|c| c.is_control() || is_format_character(c))
	{
		return Err(preprocess::Error::new(
			"must not contain control or format characters",
		));
	}
	Ok(value)
}

/// Whether a character is in Unicode's "Format" category (Cf): invisible
/// characters such as bidi overrides, zero-width spaces and the BOM.
const fn is_format_character(c: char) -> bool {
	matches!(
		c,
		'\u{00AD}' |
			'\u{0600}'..='\u{0605}' |
			'\u{061C}' |
			'\u{06DD}' |
			'\u{070F}' |
			'\u{0890}'..='\u{0891}' |
			'\u{08E2}' |
			'\u{180E}' |
			'\u{200B}'..='\u{200F}' |
			'\u{202A}'..='\u{202E}' |
			'\u{2060}'..='\u{2064}' |
			'\u{2066}'..='\u{206F}' |
			'\u{FEFF}' |
			'\u{FFF9}'..='\u{FFFB}' |
			'\u{110BD}' |
			'\u{110CD}' |
			'\u{13430}'..='\u{1343F}' |
			'\u{1BCA0}'..='\u{1BCA3}' |
			'\u{1D173}'..='\u{1D17A}' |
			'\u{E0001}' |
			'\u{E0020}'..='\u{E007F}'
	)
}

/// Validates a list request's search struct with [`ValidateSearch`].
fn validate_search_struct<S: ValidateSearch>(search: S) -> Result<S, preprocess::Error> {
	search.validate_search()?;
	Ok(search)
}

/// Treats a search that is empty after trimming as no search at all.
fn none_if_empty<T: AsRef<str>>(value: Option<T>) -> Result<Option<T>, preprocess::Error> {
	Ok(value.filter(|value| !value.as_ref().is_empty()))
}

/// This struct represents a paginated query parameter for the API.
///
/// It contains the offset and count of the list of items that should be
/// returned. A request that is paginated will always return the total count of
/// items that are available for the query in the `X-Total-Count` header (see
/// the [`TotalCountHeader`] struct for reference).
///
/// ## Example
/// An offset of 10 and a count of 5 would return the items 10, 11, 12, 13 and
/// 14 (assuming the items are zero-indexed). This means that the offset is the
/// index of the first item that should be returned and the count is the number
/// of items that should be returned.
#[preprocess::sync]
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ListResourceQuery<
	R: ListableResource,
	Q: Preprocessable<Processed: Debug + Clone + Serialize + DeserializeOwned + PartialEq> = (),
> {
	/// Sort order of the items.
	#[serde(flatten, default = "None", skip_serializing_if = "Option::is_none")]
	#[preprocess(none)]
	pub sort: Option<SortDetails<R>>,
	/// Search query that can be used to filter items in the list based on the
	/// fields that are available in the resource.
	#[serde(default, skip_serializing_if = "IsEmpty::is_empty")]
	#[preprocess(custom = "validate_search_struct")]
	pub search: R::SearchStruct,
	/// Free-text search, sent as a top-level `?q=`. Each list endpoint matches
	/// it, literally and case-insensitively, against its own text fields. An
	/// empty value (after trimming) is no search at all.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	#[preprocess(
		optional(trim, custom = "validate_search_text"),
		custom = "none_if_empty"
	)]
	pub q: Option<String>,
	/// The number of items that should be returned per page. Validated at
	/// the preprocess pass against [1, MAX_PAGE_SIZE] so callers can't
	/// request 0 (empty page with no signal) or absurd sizes (DoS-lite,
	/// plus the `usize → i32` cast in some downstream handlers would
	/// otherwise overflow).
	#[serde(default = "default_page_size")]
	#[preprocess(range(min = 1, max = MAX_PAGE_SIZE))]
	pub count: usize,
	/// The page number that should be returned. This is zero-indexed. So to get
	/// the first page, you should set this to 0, and to get the second page,
	/// you should set this to 1, etc. Capped at [MAX_PAGE] so the `page * count`
	/// offset handlers cast to `i32` can't overflow.
	#[serde(default)]
	#[preprocess(range(min = 0, max = MAX_PAGE))]
	pub page: usize,
	/// Any other query parameters that should be included in the request.
	#[serde(flatten)]
	#[preprocess]
	pub additional_query: Q,
}

impl ListResourceQuery<()> {
	/// The default page size that should be used if no page size is specified.
	/// This is currently set to 20. So if no page size is specified, the API
	/// will return a maximum of 20 items, starting from the first item. Must
	/// match the frontend pagination hook's `defaultCount` — if they diverge,
	/// the frontend's page math invents a phantom trailing page whose fetch
	/// 400s with pageOutOfBounds.
	pub const DEFAULT_PAGE_SIZE: usize = 20;
}

/// Get the default page size that should be used if no page size is
/// specified. This is currently set to 20. So if no page size is specified,
/// the API will return a maximum of 20 items, starting from the first item.
const fn default_page_size() -> usize {
	ListResourceQuery::DEFAULT_PAGE_SIZE
}

/// The hard upper bound for `count` on any paginated request. Callers can
/// request fewer items, but never more — this keeps the `usize → i32` casts
/// in some downstream handlers safe and discourages clients from pulling the
/// entire table in one round trip.
pub const MAX_PAGE_SIZE: usize = 100;

/// The highest page number a paginated request can ask for: the largest page
/// whose `page * count` offset still fits in the `i32` handlers bind it as.
pub const MAX_PAGE: usize = i32::MAX as usize / MAX_PAGE_SIZE;

impl<T, Q> Default for ListResourceQuery<T, Q>
where
	T: ListableResource,
	T::SearchStruct: Default,
	Q: Preprocessable<Processed: Debug + Clone + Serialize + DeserializeOwned + PartialEq>
		+ Default,
{
	fn default() -> Self {
		Self {
			search: T::SearchStruct::default(),
			q: None,
			sort: None,
			additional_query: Q::default(),
			count: ListResourceQuery::DEFAULT_PAGE_SIZE,
			page: 0,
		}
	}
}

impl<T, Q> RequiresResponseHeaders for ListResourceQuery<T, Q>
where
	T: ListableResource,
	Q: Preprocessable<Processed: Debug + Clone + Serialize + DeserializeOwned + PartialEq>
		+ AddTuple<TotalCountHeader>,
{
	type RequiredResponseHeaders = <Q as AddTuple<TotalCountHeader>>::ResultantTuple;
}

/// This struct represents the sorting details for a resource. It contains the
/// field that should be used to sort the resource and the order in which the
/// resource should be sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SortDetails<R>
where
	R: ListableResource,
{
	/// The field that should be used to sort the resource. This is typically
	/// an enum that contains the fields that can be used to sort the resource.
	pub sort_by: R::FieldList,
	/// The order in which the resource should be sorted. This can be either
	/// ascending or descending.
	pub sort_order: SortOrder,
}

/// This struct represents a search query for a resource. It contains the
/// resource ID that should be used to search for the resource. This is used
/// to filter the resources that are returned in a paginated request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceSearcher<const R: ResourceType> {
	/// The ID of the resource that should be searched for. This is used to
	/// filter the resources that are returned in a paginated request.
	pub resource_id: Uuid,
}

impl<const R: ResourceType> Serialize for ResourceSearcher<R> {
	fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: serde::Serializer,
	{
		self.resource_id.serialize(serializer)
	}
}

impl<'de, const R: ResourceType> Deserialize<'de> for ResourceSearcher<R> {
	fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
	where
		D: serde::Deserializer<'de>,
	{
		let resource_id = Uuid::deserialize(deserializer)?;
		Ok(ResourceSearcher { resource_id })
	}
}

// For backend

#[cfg(not(target_arch = "wasm32"))]
use sqlx::{encode::IsNull, error::BoxDynError, prelude::*};

#[cfg(not(target_arch = "wasm32"))]
impl<const R: ResourceType> Type<sqlx::Sqlite> for ResourceSearcher<R> {
	fn type_info() -> <sqlx::Sqlite as sqlx::Database>::TypeInfo {
		<Uuid as Type<sqlx::Sqlite>>::type_info()
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl<const R: ResourceType> Type<sqlx::Postgres> for ResourceSearcher<R> {
	fn type_info() -> <sqlx::Postgres as sqlx::Database>::TypeInfo {
		<Uuid as Type<sqlx::Postgres>>::type_info()
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a, const R: ResourceType> Encode<'a, sqlx::Sqlite> for ResourceSearcher<R>
where
	Uuid: Encode<'a, sqlx::Sqlite>,
{
	fn encode_by_ref(
		&self,
		buf: &mut <sqlx::Sqlite as sqlx::Database>::ArgumentBuffer,
	) -> Result<IsNull, BoxDynError> {
		self.resource_id.encode_by_ref(buf)
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a, const R: ResourceType> Encode<'a, sqlx::Postgres> for ResourceSearcher<R>
where
	Uuid: Encode<'a, sqlx::Postgres>,
{
	fn encode_by_ref(
		&self,
		buf: &mut <sqlx::Postgres as sqlx::Database>::ArgumentBuffer,
	) -> Result<IsNull, BoxDynError> {
		self.resource_id.encode_by_ref(buf)
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a, const R: ResourceType> Decode<'a, sqlx::Sqlite> for ResourceSearcher<R>
where
	Uuid: Decode<'a, sqlx::Sqlite>,
{
	fn decode(value: <sqlx::Sqlite as sqlx::Database>::ValueRef<'a>) -> Result<Self, BoxDynError> {
		Uuid::decode(value).map(|resource_id| Self { resource_id })
	}
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a, const R: ResourceType> Decode<'a, sqlx::Postgres> for ResourceSearcher<R>
where
	Uuid: Decode<'a, sqlx::Postgres>,
{
	fn decode(
		value: <sqlx::Postgres as sqlx::Database>::ValueRef<'a>,
	) -> Result<Self, BoxDynError> {
		Uuid::decode(value).map(|resource_id| Self { resource_id })
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[derive(Debug, Deserialize)]
	#[serde(rename_all = "camelCase")]
	struct TestParams {
		#[serde(default)]
		runner: Option<ResourceSearcher<{ ResourceType::Runner }>>,
	}

	#[test]
	fn resource_searcher_deserializes_from_plain_uuid_via_serde_qs() {
		let qs = "runner=a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4";
		let params: TestParams = serde_qs::from_str(qs).expect("should parse");
		assert!(params.runner.is_some());
		assert_eq!(
			params.runner.unwrap().resource_id.to_string(),
			"a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4"
		);
	}

	#[test]
	fn resource_searcher_is_none_when_absent() {
		let qs = "other=value";
		let params: TestParams = serde_qs::from_str(qs).expect("should parse");
		assert!(params.runner.is_none());
	}

	/// Search text with a control or invisible format character is rejected;
	/// ordinary text, accents and emoji are not.
	#[test]
	fn validate_search_text_rejects_control_and_format_characters() {
		for bad in [
			"a\0b",
			"tab\there",
			"rtl\u{202E}override",
			"zero\u{200B}width",
			"\u{FEFF}bom",
		] {
			assert!(
				super::validate_search_text(bad).is_err(),
				"{bad:?} should be rejected"
			);
		}
		for good in ["payments-api", "my_app 50%", "Müller", "李", "🚀"] {
			assert!(
				super::validate_search_text(good).is_ok(),
				"{good:?} should be accepted"
			);
		}
	}
}
