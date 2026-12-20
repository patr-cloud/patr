use convert_case::{Case, Casing};
use proc_macro::TokenStream;
use quote::{ToTokens, format_ident};
use syn::{
	Data,
	DataStruct,
	DeriveInput,
	Error,
	Expr,
	ExprLit,
	Lit,
	MetaNameValue,
	Path,
	Token,
	Type,
	parse::Parse,
	parse_macro_input,
	punctuated::Punctuated,
	spanned::Spanned,
};

/// The type of search that can be performed on a field
enum SearchType {
	/// Search by a resource identifier
	Resource(Path),
	/// Search by a set of enum values
	Enum(Path),
	/// Search by a range (e.g., a date range)
	Range(Path),
	/// Search by a boolean value
	Bool,
	/// Search by a string value
	String,
	/// Search by a custom type
	Custom(Path),
}

impl SearchType {
	/// Get the type to search by
	fn get_ty(&self) -> syn::Type {
		match self {
			Self::Resource(ident) => syn::parse_str(
				format!(
					"models::utils::ResourceSearcher<{{ models::rbac::ResourceType::{} }}>",
					ident.to_token_stream()
				)
				.as_str(),
			)
			.expect("Failed to parse resource searcher type"),
			Self::Enum(ident) => syn::parse_str(&format!("Vec<{}>", ident.to_token_stream()))
				.expect("Failed to parse enum type"),
			Self::Range(ident) => syn::parse_str(&format!(
				"::std::ops::RangeInclusive<{}>",
				ident.to_token_stream()
			))
			.expect("Failed to parse range type"),
			Self::Bool => syn::parse_str("bool").expect("Failed to parse bool type"),
			Self::String => syn::parse_str("String").expect("Failed to parse string type"),
			Self::Custom(ident) => syn::parse_str(&format!("{}", ident.to_token_stream()))
				.expect("Failed to parse custom search type"),
		}
	}
}

/// Provides a derive macro for the `HasHeaders` trait.
pub fn parse(input: TokenStream) -> TokenStream {
	let DeriveInput {
		data, ident, vis, ..
	} = parse_macro_input!(input as DeriveInput);
	let ident_string = ident.to_string();

	let DataStruct { fields, .. } = match data {
		Data::Struct(data) => data,
		Data::Enum(data) => {
			return Error::new(data.enum_token.span(), "expected struct")
				.into_compile_error()
				.into();
		}
		Data::Union(data) => {
			return Error::new(data.union_token.span(), "expected struct")
				.into_compile_error()
				.into();
		}
	};

	let pascal_cased_fields_list = fields
		.iter()
		.filter_map(|field| {
			let Some(name) = &field.ident else {
				return Some(Err(
					Error::new(field.span(), "expected named field").into_compile_error()
				));
			};

			const SHOULD_ALLOW_ONLY_SORTABLE_ATTRS: bool = false;

			// Allow only one `sortable` attribute per field and no data inside it.
			// If there is data inside the `sortable` attribute or if there are multiple
			// `sortable` fields, we will return an error. If the attribute is not
			// present, we will not generate a field for it.
			let sortable_attr = field
				.attrs
				.iter()
				.filter(|attr| attr.path().is_ident("sortable"))
				.collect::<Vec<_>>();

			let sortable_attr = if let [attr] = &sortable_attr[..] {
				Some(attr)
			} else if sortable_attr.len() > 1 {
				return Some(Err(Error::new(
					field.span(),
					"multiple `sortable` attributes found",
				)
				.into_compile_error()));
			} else {
				None
			};

			if let Some(attr) = sortable_attr {
				if attr.meta.require_path_only().is_err() {
					return Some(Err(Error::new(
						attr.span(),
						"expected `sortable` attribute without data",
					)
					.into_compile_error()));
				}
			} else if SHOULD_ALLOW_ONLY_SORTABLE_ATTRS {
				return None; // Skip fields without `sortable` attribute
			}

			let field = format_ident!(
				"{}",
				name.to_string()
					.as_str()
					.trim_start_matches("r#")
					.to_case(Case::Pascal)
			);
			let field_string = field.to_string();
			let original_field_string = format!("{ident_string}::{name}");

			Some(Ok(quote::quote! {
				#[doc = "This field represents the [`"]
				#[doc = #field_string]
				#[doc = "`]["]
				#[doc = #original_field_string]
				#[doc = "] field of the [`"]
				#[doc = #ident_string]
				#[doc = "`] struct that can be used to sort resources."]
				#field
			}))
		})
		.collect::<Result<Vec<_>, _>>();

	let pascal_cased_fields_list = match pascal_cased_fields_list {
		Ok(fields) => fields,
		Err(err) => return err.into(),
	};

	if pascal_cased_fields_list.is_empty() {
		return Error::new(ident.span(), "no sortable fields found")
			.into_compile_error()
			.into();
	}

	let fields_name = format_ident!("{ident}FieldList");

	let search_struct_name = format_ident!("{}SearchParams", ident);

	let search_struct_fields = fields
		.iter()
		.filter(|&field| {
			// Check if the attribute is a `search(skip)` attribute
			// If it's a path, it has to be skip
			// If it's not a path, allow it. If it's a skip, it needs to return
			// false.

			let should_skip = field.attrs.iter().any(|attr| {
				attr.path().is_ident("search") &&
					attr.meta
						.require_list()
						.ok()
						.and_then(|list| list.parse_args_with(Path::parse).ok())
						.map(|path| path.is_ident("skip"))
						.unwrap_or(false)
			});

			!should_skip
		})
		.map(|field| {
			let Some(name) = &field.ident else {
				return Err(Error::new(field.span(), "expected named field").into_compile_error());
			};

			let mut search_type = None;
			let mut name_ident = None;
			let mut resource_ident = None;
			let Type::Path(path) = &field.ty else {
				return Err(Error::new(
					field.span(),
					"cannot infer search type. Please use `search(type = \"..\")` attribute",
				)
				.to_compile_error());
			};
			let r#type = path.path.to_token_stream().to_string().replace(" ", "");

			for attr in &field.attrs {
				/*
				List of all allowed search types:
				- `search(skip)` - skip this field
				- `search(type = "resource", resource = Deployment)` - search by a resource identifier
				- `search(type = "enum", name = MyEnumDiscriminants)` - search by a set of enum value
				- `search(type = "custom", name = MyCustomSearch)` - search by a custom type
				- `search(type = "range")` - search by a range (e.g., a date range)
				*/

				if !attr.path().is_ident("search") {
					continue; // Skip attributes that are not `search`
				}

				let list = attr
					.parse_args_with(Punctuated::<MetaNameValue, Token![,]>::parse_terminated)
					.map_err(|err| err.to_compile_error())?;

				// Parse the list of items in the `search` attribute
				// and check for the `ty`, `resource`, and `name` attributes.
				for list_item in list {
					if list_item.path.is_ident("ty") {
						if search_type.is_some() {
							return Err(Error::new(
								attr.span(),
								"multiple `search(ty)` attributes found",
							)
							.to_compile_error());
						}

						let Expr::Lit(ExprLit {
							lit: Lit::Str(str), ..
						}) = list_item.value
						else {
							return Err(Error::new(
								attr.span(),
								"expected `search(ty = \"..\")` attribute",
							)
							.to_compile_error());
						};

						search_type = Some(str);
						continue;
					}

					if list_item.path.is_ident("resource") {
						if resource_ident.is_some() {
							return Err(Error::new(
								attr.span(),
								"multiple `search(resource)` attributes found",
							)
							.to_compile_error());
						}

						let Expr::Lit(ExprLit {
							lit: Lit::Str(str), ..
						}) = list_item.value
						else {
							return Err(Error::new(
								attr.span(),
								"expected `search(resource = \"..\")` attribute",
							)
							.to_compile_error());
						};

						resource_ident = Some(
							syn::parse_str(str.value().as_str()).expect("Failed to parse name"),
						);
						continue;
					}

					if list_item.path.is_ident("name") {
						if name_ident.is_some() {
							return Err(Error::new(
								attr.span(),
								"multiple `search(name)` attributes found",
							)
							.to_compile_error());
						}

						let Expr::Lit(ExprLit {
							lit: Lit::Str(str), ..
						}) = list_item.value
						else {
							return Err(Error::new(
								attr.span(),
								"expected `search(name = \"..\")` attribute",
							)
							.to_compile_error());
						};

						name_ident = Some(
							syn::parse_str(str.value().as_str()).expect("Failed to parse name"),
						);
						continue;
					}

					return Err(Error::new(
						attr.span(),
						"unknown search attribute. Expected `search(ty = \"..\")` or `search(resource = ..)`",
					)
					.to_compile_error());
				}
			}

			let search_type = if let Some(search_type) = search_type {
				match search_type.value().as_str() {
					"resource" => {
						let Some(resource_ident) = resource_ident else {
							return Err(Error::new(
								field.span(),
								"expected `search(type = \"resource\", resource = ..)` attribute",
							)
							.to_compile_error());
						};
						SearchType::Resource(resource_ident)
					}
					"enum" => {
						let Some(name_ident) = name_ident else {
							return Err(Error::new(
								field.span(),
								"expected `search(type = \"enum\", name = ..)` attribute",
							)
							.to_compile_error());
						};
						SearchType::Enum(name_ident)
					}
					"range" => SearchType::Range(
						syn::parse_str(
							r#type
								.strip_prefix("Option<")
								.map(|value| value.trim_end_matches(">"))
								.unwrap_or(&r#type),
						)
						.expect("Failed to parse range type"),
					),
					"custom" => {
						let Some(name_ident) = name_ident else {
							return Err(Error::new(
								field.span(),
								"expected `search(type = \"custom\", name = ..)` attribute",
							)
							.to_compile_error());
						};
						SearchType::Custom(name_ident)
					}
					_ => {
						return Err(
							Error::new(field.span(), "unknown search type").to_compile_error()
						);
					}
				}
			} else {
				// Try to figure out the search type based on the field type
				match r#type.as_str() {
					"bool" => SearchType::Bool,
					"String" |
					"Option<String>" |
					"::std::borrow::Cow<'static,str>" |
					"::core::option::Option<::std::borrow::Cow<'static,str>>" => SearchType::String,
					"OffsetDateTime" | "Option<OffsetDateTime>" => SearchType::Range(
						syn::parse_str("OffsetDateTime").expect("Failed to parse range type"),
					),
					"Option<Vec<IpNetwork>>" | "IpAddr" => SearchType::Custom(
						syn::parse_str("::ipnetwork::IpNetwork")
							.expect("Failed to parse custom type"),
					),
					_ => {
						return Err(Error::new(
							field.span(),
							"cannot infer search type. Please use `search(type = \"..\")` attribute",
						)
						.to_compile_error());
					}
				}
			};

			let name = if name == "r#type" {
				format_ident!("r#{}", name.to_string().as_str().trim_start_matches("r#"))
			} else {
				format_ident!("{}", name.to_string().as_str().trim_start_matches("r#"))
			};

			let name_string = name.to_string();

			let search_ty = search_type.get_ty();

			// Text filters get the same limits as the free-text `q`, including
			// each value of a list of strings (e.g. manifests' `tags`).
			let validation = match &search_type {
				SearchType::String => quote::quote! {
					if let Some(value) = &self.#name {
						models::utils::validate_search_text(value)?;
					}
				},
				SearchType::Custom(path)
					if path.to_token_stream().to_string().replace(' ', "") == "Vec<String>" =>
				{
					quote::quote! {
						if let Some(values) = &self.#name {
							for value in values {
								models::utils::validate_search_text(value)?;
							}
						}
					}
				}
				_ => quote::quote! {},
			};

			Ok((
				quote::quote! {
					#[doc = "This field represents the [`"]
					#[doc = #name_string]
					#[doc = "`] field of the [`"]
					#[doc = #ident_string]
					#[doc = "`] struct that can be used to search resources."]
					#[serde(default, skip_serializing_if = "Option::is_none")]
					pub #name: Option<#search_ty>,
				},
				(quote::quote! { #name }, validation),
			))
		})
		.collect::<Result<(Vec<_>, Vec<_>), _>>();

	let (search_struct_fields, (search_struct_field_names, search_struct_validations)) =
		match search_struct_fields {
			Ok((fields, names_and_validations)) => (
				fields,
				names_and_validations
					.into_iter()
					.unzip::<_, _, Vec<_>, Vec<_>>(),
			),
			Err(err) => return err.into(),
		};

	quote::quote! {
		#[doc = "This enum represents the fields of the [`"]
		#[doc = #ident_string]
		#[doc = "`] struct that can be used to list resources."]
		#[doc = "It is used to specify which fields should be included in the response."]
		#[doc = "It is automatically generated by the `ListableResource` derive macro."]
		#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ::serde::Serialize, ::serde::Deserialize, PartialOrd, Ord)]
		#[serde(rename_all = "camelCase")]
		#vis enum #fields_name {
			#(#pascal_cased_fields_list),*
		}

		impl models::utils::ListableResource for #ident {
			type FieldList = #fields_name;
			type SearchStruct = #search_struct_name;
		}

		#[doc = "This struct represents the search parameters for the [`"]
		#[doc = #ident_string]
		#[doc = "`] struct that can be used to search resources."]
		#[doc = "It is automatically generated by the `ListableResource` derive macro."]
		#[derive(Debug, Clone, Default, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
		#[serde(rename_all = "camelCase")]
		#vis struct #search_struct_name {
			#(#search_struct_fields)*
		}

		impl models::utils::IsEmpty for #search_struct_name {
			fn is_empty(&self) -> bool {
				#(self. #search_struct_field_names .is_none()) && *
			}
		}

		impl models::utils::ValidateSearch for #search_struct_name {
			fn validate_search(&self) -> ::core::result::Result<(), ::preprocess::Error> {
				#(#search_struct_validations)*
				Ok(())
			}
		}
	}
	.into()
}
