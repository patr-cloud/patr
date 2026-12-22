use convert_case::{Case, Casing};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
	Attribute,
	Error,
	Expr,
	ExprLit,
	ExprPath,
	Field,
	GenericArgument,
	Ident,
	Lit,
	LitChar,
	LitStr,
	Meta,
	MetaNameValue,
	Path,
	PathArguments,
	Token,
	Type,
	parse::{Parse, ParseStream},
	punctuated::Punctuated,
	spanned::Spanned,
};

/// A derive macro that turns a struct into a command of the CLI.
mod command;
/// A derive macro that turns an enum into a group of inputs of the CLI.
mod tui_group;
/// A derive macro that turns a struct into a struct of inputs of the CLI.
mod tui_struct;

pub use self::{
	command::parse as command,
	tui_group::parse as tui_group,
	tui_struct::parse as tui_struct,
};

/// The kind of input a field is
enum Kind {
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
	/// Keys with a path each, given one entry at a time
	FileMap,
	/// Any number of items, given one or several at a time
	List(Element),
	/// One of the variants of a `Group`, with the inputs of that variant
	Group,
	/// The fields of a `Struct`, each a flag prefixed with the field's name
	Struct,
}

/// The kind of input each item of a list is
enum Element {
	/// A line of text
	Text,
	/// The ID of a `Searchable`, given by name or ID or picked from a list
	Search(Path),
}

/// The code generated for one field
struct Input {
	/// The fields it adds to the args struct
	args: TokenStream2,
	/// The names of those fields
	arg_names: Vec<Ident>,
	/// The items it adds beside the args struct
	items: Option<TokenStream2>,
	/// The field it adds to the inputs struct
	field: TokenStream2,
	/// Turns what was parsed into the input of the field
	given: TokenStream2,
	/// Its row on the form, if it has one
	row: Option<TokenStream2>,
	/// Opens the prompt of its row, and says whether it was answered
	edit: Option<TokenStream2>,
	/// Takes the value of the field out of its input
	finish: TokenStream2,
	/// The field whose value scopes the lookup of this one
	scope: Option<Ident>,
	/// Whether its value is never shown
	secret: bool,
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
		let file_map = matches!(kind, Kind::FileMap);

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
			Kind::Map | Kind::FileMap => {
				let separator = separator.map_or('=', |separator| separator.value());
				let (row, edit) = if file_map {
					(
						quote! {
							crate::tui::file_map_row(
								#flag,
								#description,
								&inputs.#ident,
								#separator,
							)
						},
						quote!(crate::tui::file_map(#description, &mut inputs.#ident, child)?),
					)
				} else {
					(
						quote! {
							crate::tui::map_row(#flag, #description, &inputs.#ident, #separator)
						},
						quote! {
							crate::tui::map(#description, &mut inputs.#ident, #separator, child)?
						},
					)
				};

				return Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg)]
						pub #ident: Vec<String>,
					},
					arg_names: vec![ident.clone()],
					items: None,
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
					row: Some(row),
					edit: Some(edit),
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
					items: None,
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
					items: None,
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
					items: None,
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
			Kind::Struct => {
				let required = option_inner(ty).is_none();
				let named = |_| Error::new(inner.span(), "a `struct` is named by its path");
				let struct_args = group_type(inner, "Args").map_err(named)?;
				let struct_inputs = group_type(inner, "Inputs").map_err(named)?;
				let flags = format_ident!("{}Flags", name.to_case(Case::Pascal));
				let flags_doc = format!(" The flags of `{name}`, which all start with `--{long}-`");

				return Ok(Input {
					args: quote! {
						#(#docs)*
						#[command(flatten)]
						pub #ident: #flags,
					},
					arg_names: vec![ident.clone()],
					items: Some(quote! {
						#[doc = #flags_doc]
						#[derive(Debug, Clone)]
						pub struct #flags(pub #struct_args);

						impl ::clap::FromArgMatches for #flags {
							fn from_arg_matches(
								matches: &::clap::ArgMatches,
							) -> ::core::result::Result<Self, ::clap::Error> {
								<Self as ::clap::FromArgMatches>::from_arg_matches_mut(
									&mut matches.clone(),
								)
							}

							fn from_arg_matches_mut(
								matches: &mut ::clap::ArgMatches,
							) -> ::core::result::Result<Self, ::clap::Error> {
								::core::result::Result::Ok(Self(#struct_args::from_matches(
									matches,
									#long,
								)))
							}

							fn update_from_arg_matches(
								&mut self,
								matches: &::clap::ArgMatches,
							) -> ::core::result::Result<(), ::clap::Error> {
								*self = <Self as ::clap::FromArgMatches>::from_arg_matches(matches)?;

								::core::result::Result::Ok(())
							}
						}

						impl ::clap::Args for #flags {
							fn augment_args(cmd: ::clap::Command) -> ::clap::Command {
								#struct_args::augment(cmd, #long, #description)
							}

							fn augment_args_for_update(cmd: ::clap::Command) -> ::clap::Command {
								#struct_args::augment(cmd, #long, #description)
							}
						}
					}),
					field: quote! {
						#(#docs)*
						pub #ident: #struct_inputs,
					},
					given: quote! {
						let #ident = #struct_inputs::new(&__ctx, #flag, #ident.0).await?;
					},
					row: Some(quote! {
						<#inner as crate::tui::TuiStruct>::row(
							&inputs.#ident,
							#flag,
							#description,
							#required,
						)
					}),
					edit: Some(quote! {
						<#inner as crate::tui::TuiStruct>::edit(
							&mut inputs.#ident,
							ctx,
							#description,
							#required,
							child,
							back,
						)
						.await?
					}),
					finish: if required {
						quote! {
							crate::tui::Input::new(<#inner as crate::tui::TuiStruct>::finish(
								__inputs.#ident,
								#flag,
								#description,
								true,
							)?)
							.require(#flag, #description)?
						}
					} else {
						quote! {
							<#inner as crate::tui::TuiStruct>::finish(
								__inputs.#ident,
								#flag,
								#description,
								false,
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
					flag: #flag.to_string(),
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
			items: None,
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
struct Tui {
	/// The kind of input the field is
	kind: Kind,
	/// Whether the input is given by position instead of by flag
	positional: bool,
	/// The short version of the flag
	short: Option<LitChar>,
	/// Other names the flag goes by
	aliases: Vec<LitStr>,
	/// The field whose value scopes the lookup of a `search`
	scope: Option<Ident>,
	/// The environment variable the input is also read from
	env: Option<LitStr>,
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

		let metas = Punctuated::<Meta, Token![,]>::parse_terminated_with(input, |input| {
			if input.peek(Token![struct]) {
				return input
					.parse::<Token![struct]>()
					.map(|token| Meta::Path(Ident::new("struct", token.span).into()));
			}

			input.parse::<Meta>()
		})?;

		for meta in metas {
			match meta {
				Meta::Path(path)
					if [
						"text", "number", "secret", "flag", "select", "file", "map", "group",
						"struct",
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
						} else if path.is_ident("group") {
							Kind::Group
						} else {
							Kind::Struct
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
				Meta::List(list) if list.path.is_ident("map") => {
					if kind.is_some() {
						return Err(Error::new(list.path.span(), "expected a single kind"));
					}

					kind = Some(match list.parse_args::<Meta>()? {
						Meta::Path(value) if value.is_ident("file") => Kind::FileMap,
						value => {
							return Err(Error::new(value.span(), "`map` supports `file` values"));
						}
					});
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
				 <type>`, `map`, `list(<kind>)`, `group` or `struct`",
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

		if let Kind::Struct = kind {
			if let Some(span) = positional {
				return Err(Error::new(span, "a `struct` can't be positional"));
			}
			if let Some(default) = &default {
				return Err(Error::new(
					default.span(),
					"a `struct` can't have a `default`",
				));
			}
			if let Some(short) = &short {
				return Err(Error::new(
					short.span(),
					"a `struct` has no flag of its own to give a `short` to",
				));
			}
			if let Some(alias) = aliases.first() {
				return Err(Error::new(
					alias.span(),
					"a `struct` has no flag of its own to give an `alias` to",
				));
			}
			if let Some(env) = &env {
				return Err(Error::new(
					env.span(),
					"a `struct` has no flag of its own to read an `env` from",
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
			!matches!(kind, Kind::Map | Kind::FileMap)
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

/// What an args struct derives besides what clap parses it with, and the
/// `Debug` it is given in place of the derived one when any of its fields
/// holds a secret, which shows those as `***`. `fields` are the fields the
/// inputs add to it, each with whether it holds a secret, and `rest` adds the
/// fields that never do.
fn args_debug<'a>(
	args_ident: &Ident,
	fields: impl Iterator<Item = (&'a Ident, bool)>,
	rest: TokenStream2,
) -> (TokenStream2, Option<TokenStream2>) {
	let fields = fields.collect::<Vec<_>>();

	if !fields.iter().any(|(_, secret)| *secret) {
		return (quote!(Debug, Clone), None);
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
		quote!(Clone),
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
fn description(attrs: &[Attribute]) -> String {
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
