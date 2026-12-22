use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{
	Attribute,
	Data,
	DataStruct,
	DeriveInput,
	Error,
	Expr,
	ExprLit,
	ExprPath,
	Field,
	Fields,
	GenericArgument,
	Ident,
	Lit,
	LitBool,
	LitChar,
	LitStr,
	Meta,
	MetaNameValue,
	Path,
	PathArguments,
	Token,
	Type,
	parse::{Parse, ParseStream},
	parse_macro_input,
	punctuated::Punctuated,
	spanned::Spanned,
};

/// The kind of input a field is
pub(super) enum Kind {
	/// A line of text
	Text,
	/// A number
	Number,
	/// A line of text that is never shown
	Secret,
	/// A switch that is either given or not
	Flag,
	/// One of the choices of a `ValueEnum`
	Select,
	/// A path
	File,
	/// The ID of a `Searchable`, given by name or ID or picked from a list
	Search(Path),
	/// Keys with a value each, given one entry at a time
	Map,
	/// Any number of items, given one or several at a time
	List(Element),
	/// One of the variants of a `Group`, with the inputs of that variant
	Group,
}

/// The kind of input each item of a list is
pub(super) enum Element {
	/// A line of text
	Text,
	/// The ID of a `Searchable`, given by name or ID or picked from a list
	Search(Path),
}

/// The code generated for one field
pub(super) struct Input {
	/// The fields it adds to the args struct
	pub(super) args: TokenStream2,
	/// The names of those fields
	pub(super) arg_names: Vec<Ident>,
	/// The field it adds to the inputs struct
	pub(super) field: TokenStream2,
	/// Turns what was parsed into the input of the field
	pub(super) given: TokenStream2,
	/// Its row on the form, if it has one
	pub(super) row: Option<TokenStream2>,
	/// Opens the prompt of its row, and says whether it was answered
	pub(super) edit: Option<TokenStream2>,
	/// Takes the value of the field out of its input
	pub(super) finish: TokenStream2,
	/// The field whose value scopes the lookup of this one
	scope: Option<Ident>,
	/// Whether its value is never shown
	pub(super) secret: bool,
}

impl Parse for Input {
	fn parse(input: ParseStream) -> Result<Self, Error> {
		let field = input.call(Field::parse_named)?;
		let field = &field;

		let Some(ident) = &field.ident else {
			return Err(Error::new(field.span(), "expected a named field"));
		};

		let mut attrs = field
			.attrs
			.iter()
			.filter(|attr| attr.path().is_ident("tui"));
		let Some(attr) = attrs.next() else {
			return Err(Error::new(field.span(), "expected `#[tui(<kind>)]`"));
		};
		if let Some(extra) = attrs.next() {
			return Err(Error::new(
				extra.span(),
				"expected a single `tui` attribute",
			));
		}

		let Tui {
			kind,
			positional,
			short,
			aliases,
			scope,
			env,
			default,
			validate,
			separator,
		} = attr.parse_args::<Tui>()?;

		let docs = field
			.attrs
			.iter()
			.filter(|attr| attr.path().is_ident("doc"))
			.collect::<Vec<_>>();
		let description = description(&field.attrs);

		let name = ident.to_string().trim_start_matches("r#").to_string();
		let long = name.replace('_', "-");
		let value_name = name.to_uppercase();

		let confirmation_flag = short
			.as_ref()
			.map(|short| format!("-{}", short.value()))
			.unwrap_or_else(|| format!("--{long}"));

		let (arg, flag) = if positional {
			(quote!(value_name = #value_name), format!("<{value_name}>"))
		} else {
			let short = short.iter();
			let env = env.iter();
			(
				quote!(long = #long #(, short = #short)* #(, alias = #aliases)* #(, env = #env)*),
				format!("--{long}"),
			)
		};

		let ty = &field.ty;
		let inner = option_inner(ty).unwrap_or(ty);

		let secret = matches!(kind, Kind::Secret);
		let select = matches!(kind, Kind::Select);
		let file = matches!(kind, Kind::File);

		let (args, arg_names, given, edit) = match kind {
			Kind::Text => (
				quote! {
					#(#docs)*
					#[arg(#arg)]
					pub #ident: Option<#inner>,
				},
				vec![ident.clone()],
				quote!(#ident),
				Some(quote!(crate::tui::text(#description, &mut inputs.#ident)?)),
			),
			Kind::Number => {
				let (given, validate) = match &validate {
					Some(validate) => (
						quote! {
							#ident
								.map(|value| #validate(&value).map(|()| value))
								.transpose()
								.map_err(|error| error.for_flag(#flag))?
						},
						quote!(::core::option::Option::Some(#validate)),
					),
					None => (quote!(#ident), quote!(::core::option::Option::None)),
				};

				(
					quote! {
						#(#docs)*
						#[arg(#arg)]
						pub #ident: Option<#inner>,
					},
					vec![ident.clone()],
					given,
					Some(quote!(crate::tui::number(#description, &mut inputs.#ident, #validate)?)),
				)
			}
			Kind::Secret => (
				quote! {
					#(#docs)*
					#[arg(#arg, hide_env_values = true)]
					pub #ident: Option<#inner>,
				},
				vec![ident.clone()],
				quote!(#ident),
				Some(quote!(crate::tui::secret(#description, &mut inputs.#ident)?)),
			),
			Kind::Select => (
				quote! {
					#(#docs)*
					#[arg(#arg, value_enum)]
					pub #ident: Option<#inner>,
				},
				vec![ident.clone()],
				quote!(#ident),
				Some(quote!(crate::tui::select(#description, &mut inputs.#ident)?)),
			),
			Kind::File => (
				quote! {
					#(#docs)*
					#[arg(#arg, value_hint = ::clap::ValueHint::FilePath)]
					pub #ident: Option<#inner>,
				},
				vec![ident.clone()],
				quote!(#ident),
				Some(quote!(crate::tui::file(#description, &mut inputs.#ident)?)),
			),
			Kind::Search(target) => {
				let (given, edit) = match &scope {
					Some(scope) => (
						quote! {
							match (#ident, #scope.get()) {
								(
									::core::option::Option::Some(value),
									::core::option::Option::Some(scope),
								) => ::core::option::Option::Some(
									crate::tui::resolve::<#target>(&__ctx, scope, &value)
										.await
										.map_err(|error| error.for_flag(#flag))?,
								),
								_ => ::core::option::Option::None,
							}
						},
						quote! {
							match inputs.#scope.get() {
								::core::option::Option::Some(scope) => {
									crate::tui::search::<#target>(
										ctx,
										scope,
										#description,
										&mut inputs.#ident,
										back,
									)
									.await?
								}
								::core::option::Option::None => false,
							}
						},
					),
					None => (
						quote! {
							match #ident {
								::core::option::Option::Some(value) => ::core::option::Option::Some(
									crate::tui::resolve::<#target>(&__ctx, &(), &value)
										.await
										.map_err(|error| error.for_flag(#flag))?,
								),
								::core::option::Option::None => ::core::option::Option::None,
							}
						},
						quote! {
							crate::tui::search::<#target>(
								ctx,
								&(),
								#description,
								&mut inputs.#ident,
								back,
							)
							.await?
						},
					),
				};

				(
					quote! {
						#(#docs)*
						#[arg(#arg)]
						pub #ident: Option<String>,
					},
					vec![ident.clone()],
					given,
					Some(edit),
				)
			}
			Kind::Flag if is_bool(ty) && default.is_none() => (
				quote! {
					#(#docs)*
					#[arg(#arg)]
					pub #ident: bool,
				},
				vec![ident.clone()],
				quote!(#ident.then_some(true)),
				Some(quote!(crate::tui::flag(#description, &mut inputs.#ident)?)),
			),
			Kind::Flag if is_confirmation(ty) => (
				quote! {
					#(#docs)*
					#[arg(#arg)]
					pub #ident: bool,
				},
				vec![ident.clone()],
				quote! {
					::core::option::Option::Some(crate::context::Confirmation {
						given: #ident,
						flag: #confirmation_flag,
					})
				},
				None,
			),
			Kind::Flag if is_bool(inner) => {
				let negated = format_ident!("no_{name}");
				let negated_name = negated.to_string();
				let negated_long = format!("no-{long}");
				let negated_doc = format!(" The opposite of `--{long}`");

				let (switch, value) = match &env {
					Some(_) => (
						quote! {
							#[arg(
								#arg,
								overrides_with = #negated_name,
								num_args = 0..=1,
								require_equals = true,
								default_missing_value = "true",
								value_parser = ::clap::builder::BoolishValueParser::new()
							)]
							pub #ident: Option<bool>,
						},
						quote!(#ident),
					),
					None => (
						quote! {
							#[arg(#arg, overrides_with = #negated_name)]
							pub #ident: bool,
						},
						quote!(#ident.then_some(true)),
					),
				};

				(
					quote! {
						#(#docs)*
						#switch
						#[doc = #negated_doc]
						#[arg(long = #negated_long, overrides_with = #name)]
						pub #negated: bool,
					},
					vec![ident.clone(), negated.clone()],
					quote! {
						if #negated {
							::core::option::Option::Some(false)
						} else {
							#value
						}
					},
					Some(quote!(crate::tui::flag(#description, &mut inputs.#ident)?)),
				)
			}
			Kind::Map => {
				let separator = separator.map_or('=', |separator| separator.value());

				return Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg)]
						pub #ident: Vec<String>,
					},
					arg_names: vec![ident.clone()],
					field: quote! {
						#(#docs)*
						pub #ident: crate::tui::Input<#ty>,
					},
					given: quote! {
						let #ident = crate::tui::Input::new(
							crate::tui::parse_entries(#ident, #separator)
								.map_err(|error| error.for_flag(#flag))?,
						);
					},
					row: Some(quote! {
						crate::tui::map_row(#flag, #description, &inputs.#ident, #separator)
					}),
					edit: Some(quote! {
						crate::tui::map(#description, &mut inputs.#ident, #separator, child)?
					}),
					finish: quote!(__inputs.#ident.into_value().unwrap_or_default()),
					scope: None,
					secret: false,
				});
			}
			Kind::List(Element::Text) => {
				let required = option_inner(ty).is_none();

				return Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg, value_delimiter = ',')]
						pub #ident: Vec<String>,
					},
					arg_names: vec![ident.clone()],
					field: quote! {
						#(#docs)*
						pub #ident: crate::tui::Input<#inner>,
					},
					given: quote! {
						let #ident = crate::tui::Input::new(crate::tui::parse_items(#ident));
					},
					row: Some(quote! {
						crate::tui::text_list_row(#flag, #description, &inputs.#ident, #required)
					}),
					edit: Some(quote! {
						crate::tui::text_list(#description, &mut inputs.#ident, child)?
					}),
					finish: if required {
						quote!(__inputs.#ident.require(#flag, #description)?)
					} else {
						quote!(__inputs.#ident.into_value())
					},
					scope: None,
					secret: false,
				});
			}
			Kind::List(Element::Search(target)) => {
				let required = option_inner(ty).is_none();

				return Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg, value_delimiter = ',')]
						pub #ident: Vec<String>,
					},
					arg_names: vec![ident.clone()],
					field: quote! {
						#(#docs)*
						pub #ident: crate::tui::Input<
							::std::vec::Vec<(
								<#target as crate::tui::Searchable>::Id,
								::std::string::String,
							)>,
						>,
					},
					given: quote! {
						let #ident = crate::tui::Input::new(
							crate::tui::resolve_items::<#target>(&__ctx, #ident)
								.await
								.map_err(|error| error.for_flag(#flag))?,
						);
					},
					row: Some(quote! {
						crate::tui::search_list_row(#flag, #description, &inputs.#ident, #required)
					}),
					edit: Some(quote! {
						crate::tui::search_list::<#target>(
							ctx,
							#description,
							&mut inputs.#ident,
							child,
							back,
						)
						.await?
					}),
					finish: if required {
						quote! {
							__inputs
								.#ident
								.require(#flag, #description)?
								.into_iter()
								.map(|(id, _)| id)
								.collect()
						}
					} else {
						quote! {
							__inputs
								.#ident
								.into_value()
								.map(|items| items.into_iter().map(|(id, _)| id).collect())
						}
					},
					scope: None,
					secret: false,
				});
			}
			Kind::Group => {
				let required = option_inner(ty).is_none();
				let group_variant = group_type(inner, "Variant")?;
				let group_args = group_type(inner, "Args")?;
				let group_inputs = group_type(inner, "Inputs")?;
				let flags = format_ident!("{name}_flags");
				let flags_doc = format!(" The flags of what `--{long}` picks");

				return Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg, value_enum, help_heading = #group_args::HEADING)]
						pub #ident: Option<#group_variant>,
						#[doc = #flags_doc]
						#[command(flatten)]
						pub #flags: #group_args,
					},
					arg_names: vec![ident.clone(), flags.clone()],
					field: quote! {
						#(#docs)*
						pub #ident: #group_inputs,
					},
					given: quote! {
						let #ident = #group_inputs::new(&__ctx, #flag, #ident, #flags).await?;
					},
					row: Some(quote! {
						<#inner as crate::tui::Group>::row(
							&inputs.#ident,
							#flag,
							#description,
							#required,
						)
					}),
					edit: Some(quote! {
						<#inner as crate::tui::Group>::edit(
							&mut inputs.#ident,
							ctx,
							#description,
							child,
							back,
						)
						.await?
					}),
					finish: if required {
						quote! {
							crate::tui::Input::new(<#inner as crate::tui::Group>::finish(
								__inputs.#ident,
								#flag,
								#description,
							)?)
							.require(#flag, #description)?
						}
					} else {
						quote! {
							<#inner as crate::tui::Group>::finish(
								__inputs.#ident,
								#flag,
								#description,
							)?
						}
					},
					scope: None,
					secret: false,
				});
			}
			Kind::Flag => {
				return Err(Error::new(
					ty.span(),
					"a `flag` is a `bool`, an `Option<bool>` or a `Confirmation`",
				));
			}
		};

		let required = option_inner(ty).is_none() && !is_bool(ty);
		let row = edit.is_some().then(|| {
			let value = if is_bool(ty) {
				quote! {
					::core::option::Option::Some(
						inputs.#ident.get().copied().unwrap_or_default().to_string(),
					)
				}
			} else if secret {
				quote!(inputs.#ident.get().map(|_| "***".to_string()))
			} else if select {
				quote! {
					inputs
						.#ident
						.get()
						.and_then(::clap::ValueEnum::to_possible_value)
						.map(|choice| choice.get_name().to_string())
				}
			} else if file {
				quote!(inputs.#ident.get().map(|path| path.display().to_string()))
			} else {
				quote!(inputs.#ident.shown())
			};
			let needs = scope
				.as_ref()
				.map(|scope| {
					let scope_name = scope.to_string().replace('_', " ");

					quote!(inputs.#scope.get().is_none().then_some(#scope_name))
				})
				.unwrap_or_else(|| quote!(::core::option::Option::None));

			quote! {
				crate::tui::Row {
					flag: #flag,
					description: #description,
					value: #value,
					required: #required,
					needs: #needs,
					children: ::std::vec::Vec::new(),
				}
			}
		});

		let finish = if is_bool(ty) {
			quote!(__inputs.#ident.into_value().unwrap_or_default())
		} else if required {
			quote!(__inputs.#ident.require(#flag, #description)?)
		} else {
			quote!(__inputs.#ident.into_value())
		};

		Ok(Input {
			args,
			arg_names,
			field: quote! {
				#(#docs)*
				pub #ident: crate::tui::Input<#inner>,
			},
			given: match default {
				Some(default) => quote! {
					let mut #ident = crate::tui::Input::new(#given);
					#ident.fill(#default);
				},
				None => quote! {
					let #ident = crate::tui::Input::new(#given);
				},
			},
			row,
			edit,
			finish,
			scope,
			secret,
		})
	}
}

/// What `#[tui(…)]` says about a field
pub(super) struct Tui {
	/// The kind of input the field is
	pub(super) kind: Kind,
	/// Whether the input is given by position instead of by flag
	pub(super) positional: bool,
	/// The short version of the flag
	short: Option<LitChar>,
	/// Other names the flag goes by
	aliases: Vec<LitStr>,
	/// The field whose value scopes the lookup of a `search`
	pub(super) scope: Option<Ident>,
	/// The environment variable the input is also read from
	pub(super) env: Option<LitStr>,
	/// The value the input starts with
	default: Option<Expr>,
	/// The function that refuses values of a `number`
	validate: Option<Path>,
	/// What the key and the value of an entry of a `map` are written with
	/// between them
	separator: Option<LitChar>,
}

impl Parse for Tui {
	fn parse(input: ParseStream) -> Result<Self, Error> {
		let span = input.span();

		let mut kind = None;
		let mut positional = None;
		let mut short = None;
		let mut aliases = Vec::new();
		let mut scope = None;
		let mut env = None;
		let mut default = None;
		let mut validate = None;
		let mut separator = None;

		for meta in Punctuated::<Meta, Token![,]>::parse_terminated(input)? {
			match meta {
				Meta::Path(path)
					if [
						"text", "number", "secret", "flag", "select", "file", "map", "group",
					]
					.iter()
					.any(|name| path.is_ident(name)) =>
				{
					if kind.is_some() {
						return Err(Error::new(path.span(), "expected a single kind"));
					}

					kind = Some(
						if path.is_ident("text") {
							Kind::Text
						} else if path.is_ident("number") {
							Kind::Number
						} else if path.is_ident("secret") {
							Kind::Secret
						} else if path.is_ident("flag") {
							Kind::Flag
						} else if path.is_ident("select") {
							Kind::Select
						} else if path.is_ident("file") {
							Kind::File
						} else if path.is_ident("map") {
							Kind::Map
						} else {
							Kind::Group
						},
					);
				}
				Meta::NameValue(MetaNameValue {
					path,
					value:
						Expr::Path(ExprPath {
							qself: None,
							path: target,
							..
						}),
					..
				}) if path.is_ident("search") => {
					if kind.is_some() {
						return Err(Error::new(path.span(), "expected a single kind"));
					}

					kind = Some(Kind::Search(target));
				}
				Meta::List(list) if list.path.is_ident("list") => {
					if kind.is_some() {
						return Err(Error::new(list.path.span(), "expected a single kind"));
					}

					kind = Some(Kind::List(match list.parse_args::<Meta>()? {
						Meta::Path(element) if element.is_ident("text") => Element::Text,
						Meta::NameValue(MetaNameValue {
							path: element,
							value:
								Expr::Path(ExprPath {
									qself: None,
									path: target,
									..
								}),
							..
						}) if element.is_ident("search") => Element::Search(target),
						element => {
							return Err(Error::new(
								element.span(),
								"`list` supports `text` and `search` elements",
							));
						}
					}));
				}
				Meta::Path(path) if path.is_ident("positional") => {
					positional = Some(path.span());
				}
				Meta::NameValue(MetaNameValue {
					path,
					value: Expr::Lit(ExprLit {
						lit: Lit::Char(value),
						..
					}),
					..
				}) if path.is_ident("short") => {
					short = Some(value);
				}
				Meta::NameValue(MetaNameValue {
					path,
					value: Expr::Lit(ExprLit {
						lit: Lit::Str(value),
						..
					}),
					..
				}) if path.is_ident("alias") => {
					aliases.push(value);
				}
				Meta::NameValue(MetaNameValue {
					path,
					value:
						Expr::Path(ExprPath {
							qself: None,
							path: field,
							..
						}),
					..
				}) if path.is_ident("scope") => {
					let Some(field) = field.get_ident() else {
						return Err(Error::new(field.span(), "expected the name of a field"));
					};

					scope = Some(field.clone());
				}
				Meta::NameValue(MetaNameValue {
					path,
					value: Expr::Lit(ExprLit {
						lit: Lit::Str(value),
						..
					}),
					..
				}) if path.is_ident("env") => {
					env = Some(value);
				}
				Meta::NameValue(MetaNameValue { path, value, .. }) if path.is_ident("default") => {
					default = Some(value);
				}
				Meta::NameValue(MetaNameValue {
					path,
					value:
						Expr::Path(ExprPath {
							qself: None,
							path: function,
							..
						}),
					..
				}) if path.is_ident("validate") => {
					validate = Some(function);
				}
				Meta::NameValue(MetaNameValue {
					path,
					value: Expr::Lit(ExprLit {
						lit: Lit::Char(value),
						..
					}),
					..
				}) if path.is_ident("separator") => {
					separator = Some(value);
				}
				meta => {
					return Err(Error::new(meta.span(), "unknown `tui` kind or modifier"));
				}
			}
		}

		let Some(kind) = kind else {
			return Err(Error::new(
				span,
				"expected a kind: `text`, `number`, `secret`, `flag`, `select`, `file`, `search = \
				 <type>`, `map`, `list(<kind>)` or `group`",
			));
		};

		if let Kind::List(_) = kind {
			if let Some(span) = positional {
				return Err(Error::new(span, "a `list` can't be positional"));
			}
			if let Some(scope) = &scope {
				return Err(Error::new(scope.span(), "a `list` can't have a `scope`"));
			}
			if let Some(default) = &default {
				return Err(Error::new(
					default.span(),
					"a `list` can't have a `default`",
				));
			}
		}

		if let Kind::Group = kind {
			if let Some(span) = positional {
				return Err(Error::new(span, "a `group` can't be positional"));
			}
			if let Some(default) = &default {
				return Err(Error::new(
					default.span(),
					"a `group` can't have a `default`",
				));
			}
		}

		if let Some(scope) = &scope &&
			!matches!(kind, Kind::Search(_))
		{
			return Err(Error::new(
				scope.span(),
				"only a `search` can have a `scope`",
			));
		}

		if let Some(validate) = &validate &&
			!matches!(kind, Kind::Number)
		{
			return Err(Error::new(
				validate.span(),
				"only a `number` can have a `validate`",
			));
		}

		if let Some(separator) = &separator &&
			!matches!(kind, Kind::Map)
		{
			return Err(Error::new(
				separator.span(),
				"only a `map` can have a `separator`",
			));
		}

		if let Some(span) = positional {
			if matches!(kind, Kind::Flag) {
				return Err(Error::new(span, "a `flag` can't be positional"));
			}
			if short.is_some() || !aliases.is_empty() {
				return Err(Error::new(
					span,
					"a positional has no flag to give a `short` or an `alias` to",
				));
			}
			if env.is_some() {
				return Err(Error::new(span, "a positional can't have an `env`"));
			}
		}

		Ok(Self {
			kind,
			positional: positional.is_some(),
			short,
			aliases,
			scope,
			env,
			default,
			validate,
			separator,
		})
	}
}

/// Provides a derive macro for the `Command` trait.
pub fn parse(input: TokenStream) -> TokenStream {
	let input = parse_macro_input!(input as DeriveInput);

	expand(input)
		.unwrap_or_else(Error::into_compile_error)
		.into()
}

/// Generates the args struct of a command, and how it is run
fn expand(input: DeriveInput) -> Result<TokenStream2, Error> {
	let DeriveInput {
		attrs,
		vis,
		ident,
		data,
		..
	} = input;

	let Data::Struct(DataStruct {
		fields: Fields::Named(fields),
		..
	}) = data
	else {
		return Err(Error::new(
			ident.span(),
			"expected a struct with named fields",
		));
	};

	let mut submit = None;
	let mut validate = None;
	let mut form = true;
	for attr in attrs.iter().filter(|attr| attr.path().is_ident("command")) {
		attr.parse_nested_meta(|meta| {
			if meta.path.is_ident("submit") {
				submit = Some(meta.value()?.parse::<LitStr>()?.value());
				return Ok(());
			}
			if meta.path.is_ident("validate") {
				validate = Some(meta.value()?.parse::<Path>()?);
				return Ok(());
			}
			if meta.path.is_ident("form") {
				form = meta.value()?.parse::<LitBool>()?.value();
				return Ok(());
			}

			Err(meta.error("unknown `command` attribute"))
		})?;
	}
	let submit = submit.unwrap_or_else(|| "Submit".to_string());
	let title = description(&attrs);

	let context = quote!(<#ident as crate::command::Command>::Context);

	let inputs = fields
		.named
		.iter()
		.map(|field| syn::parse2::<Input>(field.to_token_stream()))
		.collect::<Result<Vec<_>, _>>()?;

	for (index, input) in inputs.iter().enumerate() {
		let Some(scope) = &input.scope else {
			continue;
		};

		let Some((position, field)) = fields
			.named
			.iter()
			.enumerate()
			.find(|(_, field)| field.ident.as_ref() == Some(scope))
		else {
			return Err(Error::new(
				scope.span(),
				format!("no field is named `{scope}`"),
			));
		};

		if position >= index {
			return Err(Error::new(
				scope.span(),
				"a `scope` has to be declared before the field it scopes",
			));
		}

		if option_inner(&field.ty).is_some() {
			return Err(Error::new(scope.span(), "a `scope` can't be optional"));
		}
	}

	let edits = fields
		.named
		.iter()
		.zip(&inputs)
		.filter_map(|(field, input)| Some((field, input.edit.as_ref()?)))
		.enumerate()
		.map(|(index, (field, edit))| {
			let scoped = fields
				.named
				.iter()
				.zip(&inputs)
				.filter(|(_, input)| input.scope.is_some() && input.scope == field.ident)
				.map(|(field, _)| &field.ident)
				.collect::<Vec<_>>();

			if scoped.is_empty() {
				return quote! {
					#index => {
						#edit;
					}
				};
			}

			quote! {
				#index => {
					if #edit {
						#(inputs.#scoped.clear();)*
					}
				}
			}
		})
		.collect::<Vec<_>>();

	let args_ident = format_ident!("{ident}Args");
	let args_doc = format!(" The flags of [`{ident}`]");
	let inputs_ident = format_ident!("{ident}Inputs");
	let inputs_doc = format!(" The inputs of [`{ident}`] while they are being filled in");
	let arg_fields = inputs.iter().map(|input| &input.args);
	let arg_names = inputs.iter().flat_map(|input| &input.arg_names);
	let input_fields = inputs.iter().map(|input| &input.field);
	let givens = inputs.iter().map(|input| &input.given);
	let rows = inputs.iter().filter_map(|input| input.row.as_ref());
	let finishes = inputs.iter().map(|input| &input.finish);
	let validate = validate.iter();
	let field_names = fields
		.named
		.iter()
		.map(|field| &field.ident)
		.collect::<Vec<_>>();

	let (interactive_arg, interactive_name, interactive, command) = if form {
		(
			Some(quote! {
				#[doc = " Open the form to set the inputs, even when they are all provided"]
				#[arg(long = "interactive")]
				pub interactive: bool,
			}),
			Some(quote!(interactive,)),
			quote!(interactive),
			quote!(crate::tui::form::<#ident>(__inputs, &__ctx, &__ctx).await?),
		)
	} else {
		(
			None,
			None,
			quote!(false),
			quote!(<#ident as crate::tui::Form>::finish(__inputs)?),
		)
	};

	let debug_interactive = form.then(|| quote!(.field("interactive", &self.interactive)));
	let (derives, debug) = args_debug(
		&args_ident,
		inputs
			.iter()
			.flat_map(|input| input.arg_names.iter().map(move |name| (name, input.secret))),
		quote! {
			#debug_interactive
			.field("context_flags", &self.context_flags)
		},
	);

	Ok(quote! {
		#[doc = #args_doc]
		#[derive(#derives)]
		#vis struct #args_ident {
			#(#arg_fields)*
			#interactive_arg
			#[doc = " The flags of the command's context"]
			#[command(flatten)]
			pub context_flags: <#context as crate::context::Context>::Flags,
		}

		#debug

		#[doc = #inputs_doc]
		#[derive(Clone)]
		#vis struct #inputs_ident {
			#(#input_fields)*
		}

		impl crate::tui::Form for #ident {
			type Inputs = #inputs_ident;

			const TITLE: &'static str = #title;
			const SUBMIT: &'static str = #submit;

			#[allow(unused_variables)]
			fn rows(inputs: &Self::Inputs) -> ::std::vec::Vec<crate::tui::Row> {
				::std::vec![#(#rows,)*]
			}

			#[allow(unused_variables)]
			async fn edit(
				inputs: &mut Self::Inputs,
				ctx: &#context,
				index: usize,
				child: ::core::option::Option<usize>,
				back: bool,
			) -> ::core::result::Result<(), crate::error::AppError> {
				match index {
					#(#edits)*
					_ => {}
				}

				::core::result::Result::Ok(())
			}

			fn finish(
				__inputs: Self::Inputs,
			) -> ::core::result::Result<Self, crate::error::AppError> {
				let __command = Self { #(#field_names: #finishes,)* };

				#(#validate(&__command)?;)*

				::core::result::Result::Ok(__command)
			}
		}

		impl #args_ident {
			/// Runs the command with these flags
			pub async fn run(
				self,
				global_args: crate::commands::GlobalArgs,
				state: crate::utils::AppState,
			) -> ::core::result::Result<
				crate::command::Output<::serde_json::Value>,
				crate::error::AppError,
			> {
				let Self { #(#arg_names,)* #interactive_name context_flags } = self;

				<<#ident as crate::command::Command>::Output as crate::command::CommandResult>::supports(
					global_args.output,
				)?;

				let __ctx = <#context as crate::context::Context>::build(
					context_flags,
					crate::context::LocalContext::new(state, global_args.output, #interactive)?,
				)
				.await?;

				#(#givens)*
				let mut __inputs = #inputs_ident { #(#field_names,)* };

				<#ident as crate::command::Command>::prepare(&mut __inputs, &__ctx).await?;

				let __command = #command;

				let __output = crate::command::Command::execute(__command, &__ctx).await?;

				::core::result::Result::Ok(crate::command::CommandResult::into_untyped(__output))
			}
		}
	})
}

/// What an args struct derives, and the `Debug` it is given in place of the
/// derived one when any of its fields holds a secret, which shows those as
/// `***`. `fields` are the fields the inputs add to it, each with whether it
/// holds a secret, and `rest` adds the fields that never do.
pub(super) fn args_debug<'a>(
	args_ident: &Ident,
	fields: impl Iterator<Item = (&'a Ident, bool)>,
	rest: TokenStream2,
) -> (TokenStream2, Option<TokenStream2>) {
	let fields = fields.collect::<Vec<_>>();

	if !fields.iter().any(|(_, secret)| *secret) {
		return (quote!(Debug, Clone, ::clap::Args), None);
	}

	let args_name = args_ident.to_string();
	let debug_fields = fields.into_iter().map(|(name, secret)| {
		let label = name.to_string();

		if secret {
			quote!(.field(#label, &self.#name.as_ref().map(|_| "***")))
		} else {
			quote!(.field(#label, &self.#name))
		}
	});

	(
		quote!(Clone, ::clap::Args),
		Some(quote! {
			impl ::core::fmt::Debug for #args_ident {
				fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
					f.debug_struct(#args_name)
						#(#debug_fields)*
						#rest
						.finish()
				}
			}
		}),
	)
}

/// The first paragraph of a doc comment, on one line
pub(super) fn description(attrs: &[Attribute]) -> String {
	attrs
		.iter()
		.filter(|attr| attr.path().is_ident("doc"))
		.filter_map(|attr| {
			let Meta::NameValue(MetaNameValue {
				value: Expr::Lit(ExprLit {
					lit: Lit::Str(line),
					..
				}),
				..
			}) = &attr.meta
			else {
				return None;
			};

			Some(line.value().trim().to_string())
		})
		.take_while(|line| !line.is_empty())
		.collect::<Vec<_>>()
		.join(" ")
}

/// A type `#[derive(TuiGroup)]` generates beside a group, which is named
/// after the group with `suffix` after it, at the path the group is at
fn group_type(ty: &Type, suffix: &str) -> Result<Path, Error> {
	let Type::Path(type_path) = ty else {
		return Err(Error::new(ty.span(), "a `group` is named by its path"));
	};

	let mut path = type_path.path.clone();

	let Some(segment) = path
		.segments
		.last_mut()
		.filter(|segment| type_path.qself.is_none() && segment.arguments.is_none())
	else {
		return Err(Error::new(ty.span(), "a `group` is named by its path"));
	};

	segment.ident = format_ident!("{}{suffix}", segment.ident);

	Ok(path)
}

/// The `T` of an `Option<T>`
fn option_inner(ty: &Type) -> Option<&Type> {
	let Type::Path(type_path) = ty else {
		return None;
	};

	if type_path.qself.is_some() {
		return None;
	}

	let segment = type_path.path.segments.last()?;
	if segment.ident != "Option" {
		return None;
	}

	let PathArguments::AngleBracketed(args) = &segment.arguments else {
		return None;
	};

	args.args.iter().find_map(|argument| match argument {
		GenericArgument::Type(ty) => Some(ty),
		_ => None,
	})
}

/// Whether a type is `Confirmation`, a command's own confirmation flag
fn is_confirmation(ty: &Type) -> bool {
	matches!(
		ty,
		Type::Path(type_path)
			if type_path.qself.is_none() &&
				type_path
					.path
					.segments
					.last()
					.is_some_and(|segment| segment.ident == "Confirmation")
	)
}

/// Whether a type is `bool`
fn is_bool(ty: &Type) -> bool {
	matches!(ty, Type::Path(type_path) if type_path.qself.is_none() && type_path.path.is_ident("bool"))
}
