use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{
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
enum Kind {
	/// A line of text
	Text,
	/// A switch that is either given or not
	Flag,
	/// The ID of a `Searchable`, given by name or ID or picked from a list
	Search(Path),
}

/// The code generated for one field
struct Input {
	/// The fields it adds to the args struct
	args: TokenStream2,
	/// The names of those fields
	arg_names: Vec<Ident>,
	/// Records the input as missing if it is required and wasn't given
	check: TokenStream2,
	/// Turns what was parsed into the value of the field
	fill: TokenStream2,
	/// The field whose value scopes the lookup of this one
	scope: Option<Ident>,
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
		} = attr.parse_args::<Tui>()?;

		let docs = field
			.attrs
			.iter()
			.filter(|attr| attr.path().is_ident("doc"))
			.collect::<Vec<_>>();
		let description = docs
			.iter()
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
			.join(" ");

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
			(
				quote!(long = #long #(, short = #short)* #(, alias = #aliases)*),
				format!("--{long}"),
			)
		};

		match kind {
			Kind::Text => {
				let Some(inner) = option_inner(&field.ty) else {
					let ty = &field.ty;

					return Ok(Input {
						args: quote! {
							#(#docs)*
							#[arg(#arg)]
							pub #ident: Option<#ty>,
						},
						arg_names: vec![ident.clone()],
						check: quote! {
							if #ident.is_none() {
								__missing.push(crate::error::MissingFlag {
									flag: #flag.to_string(),
									description: #description.to_string(),
								});
							}
						},
						fill: quote! {
							let #ident = match #ident {
								::core::option::Option::Some(value) => value,
								::core::option::Option::None => {
									crate::tui::text(#description)?
								}
							};
						},
						scope: None,
					});
				};

				Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg)]
						pub #ident: Option<#inner>,
					},
					arg_names: vec![ident.clone()],
					check: quote!(),
					fill: quote!(),
					scope: None,
				})
			}
			Kind::Search(target) => {
				let scope_value = scope
					.as_ref()
					.map(|scope| quote!(&#scope))
					.unwrap_or_else(|| quote!(&()));

				if option_inner(&field.ty).is_none() {
					return Ok(Input {
						args: quote! {
							#(#docs)*
							#[arg(#arg)]
							pub #ident: Option<String>,
						},
						arg_names: vec![ident.clone()],
						check: quote! {
							if #ident.is_none() {
								__missing.push(crate::error::MissingFlag {
									flag: #flag.to_string(),
									description: #description.to_string(),
								});
							}
						},
						fill: quote! {
							let #ident = match #ident {
								::core::option::Option::Some(value) => {
									crate::tui::resolve::<#target>(&__ctx, #scope_value, &value)
										.await
										.map_err(|error| error.for_flag(#flag))?
								}
								::core::option::Option::None => {
									crate::tui::search::<#target>(&__ctx, #scope_value, #description)
										.await?
								}
							};
						},
						scope,
					});
				}

				Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg)]
						pub #ident: Option<String>,
					},
					arg_names: vec![ident.clone()],
					check: quote!(),
					fill: quote! {
						let #ident = match #ident {
							::core::option::Option::Some(value) => ::core::option::Option::Some(
								crate::tui::resolve::<#target>(&__ctx, #scope_value, &value)
									.await
									.map_err(|error| error.for_flag(#flag))?,
							),
							::core::option::Option::None => ::core::option::Option::None,
						};
					},
					scope,
				})
			}
			Kind::Flag if is_bool(&field.ty) => Ok(Input {
				args: quote! {
					#(#docs)*
					#[arg(#arg)]
					pub #ident: bool,
				},
				arg_names: vec![ident.clone()],
				check: quote!(),
				fill: quote!(),
				scope: None,
			}),
			Kind::Flag if is_confirmation(&field.ty) => Ok(Input {
				args: quote! {
					#(#docs)*
					#[arg(#arg)]
					pub #ident: bool,
				},
				arg_names: vec![ident.clone()],
				check: quote!(),
				fill: quote! {
					let #ident = crate::context::Confirmation {
						given: #ident,
						flag: #confirmation_flag,
					};
				},
				scope: None,
			}),
			Kind::Flag if option_inner(&field.ty).is_some_and(is_bool) => {
				let negated = format_ident!("no_{name}");
				let negated_name = negated.to_string();
				let negated_long = format!("no-{long}");
				let negated_doc = format!(" The opposite of `--{long}`");

				Ok(Input {
					args: quote! {
						#(#docs)*
						#[arg(#arg, overrides_with = #negated_name)]
						pub #ident: bool,
						#[doc = #negated_doc]
						#[arg(long = #negated_long, overrides_with = #name)]
						pub #negated: bool,
					},
					arg_names: vec![ident.clone(), negated.clone()],
					check: quote!(),
					fill: quote! {
						let #ident = if #ident {
							::core::option::Option::Some(true)
						} else if #negated {
							::core::option::Option::Some(false)
						} else {
							::core::option::Option::None
						};
					},
					scope: None,
				})
			}
			Kind::Flag => Err(Error::new(
				field.ty.span(),
				"a `flag` is a `bool`, an `Option<bool>` or a `Confirmation`",
			)),
		}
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
}

impl Parse for Tui {
	fn parse(input: ParseStream) -> Result<Self, Error> {
		let span = input.span();

		let mut kind = None;
		let mut positional = None;
		let mut short = None;
		let mut aliases = Vec::new();
		let mut scope = None;

		for meta in Punctuated::<Meta, Token![,]>::parse_terminated(input)? {
			match meta {
				Meta::Path(path) if path.is_ident("text") || path.is_ident("flag") => {
					if kind.is_some() {
						return Err(Error::new(path.span(), "expected a single kind"));
					}

					kind = Some(
						if path.is_ident("text") {
							Kind::Text
						} else {
							Kind::Flag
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
					if matches!(value.value(), 'o' | 'w') {
						return Err(Error::new(
							value.span(),
							"`-o` and `-w` are reserved for `--output-type` and `--workspace`",
						));
					}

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
				meta => {
					return Err(Error::new(meta.span(), "unknown `tui` kind or modifier"));
				}
			}
		}

		let Some(kind) = kind else {
			return Err(Error::new(
				span,
				"expected a kind: `text`, `flag` or `search = <type>`",
			));
		};

		if let Some(scope) = &scope &&
			!matches!(kind, Kind::Search(_))
		{
			return Err(Error::new(
				scope.span(),
				"only a `search` can have a `scope`",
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
		}

		Ok(Self {
			kind,
			positional: positional.is_some(),
			short,
			aliases,
			scope,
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

	for attr in attrs.iter().filter(|attr| attr.path().is_ident("command")) {
		attr.parse_nested_meta(|meta| Err(meta.error("unknown `command` attribute")))?;
	}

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

	let args_ident = format_ident!("{ident}Args");
	let args_doc = format!(" The flags of [`{ident}`]");
	let arg_fields = inputs.iter().map(|input| &input.args);
	let arg_names = inputs.iter().flat_map(|input| &input.arg_names);
	let checks = inputs.iter().map(|input| &input.check);
	let fills = inputs.iter().map(|input| &input.fill);
	let field_names = fields.named.iter().map(|field| &field.ident);

	Ok(quote! {
		#[doc = #args_doc]
		#[derive(Debug, Clone, ::clap::Args)]
		#vis struct #args_ident {
			#(#arg_fields)*
			#[doc = " The flags of the command's context"]
			#[command(flatten)]
			pub context_flags: <#context as crate::context::Context>::Flags,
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
				let Self { #(#arg_names,)* context_flags } = self;

				<<#ident as crate::command::Command>::Output as crate::command::CommandResult>::supports(
					global_args.output,
				)?;

				let __ctx = <#context as crate::context::Context>::build(
					context_flags,
					crate::context::LocalContext::new(state, global_args.output),
				)
				.await?;

				#[allow(unused_mut)]
				let mut __missing = ::std::vec::Vec::new();
				#(#checks)*
				if !__missing.is_empty() && !__ctx.interactable() {
					return ::core::result::Result::Err(crate::error::AppError::MissingInput {
						flags: __missing,
					});
				}

				#(#fills)*

				let __output = crate::command::Command::execute(
					#ident { #(#field_names,)* },
					&__ctx,
				)
				.await?;

				::core::result::Result::Ok(crate::command::CommandResult::into_untyped(__output))
			}
		}
	})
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
