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
			(
				quote!(long = #long #(, short = #short)* #(, alias = #aliases)*),
				format!("--{long}"),
			)
		};

		let ty = &field.ty;
		let inner = option_inner(ty).unwrap_or(ty);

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
			Kind::Flag if is_bool(ty) => (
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
			Kind::Flag if option_inner(ty).is_some_and(is_bool) => {
				let negated = format_ident!("no_{name}");
				let negated_name = negated.to_string();
				let negated_long = format!("no-{long}");
				let negated_doc = format!(" The opposite of `--{long}`");

				(
					quote! {
						#(#docs)*
						#[arg(#arg, overrides_with = #negated_name)]
						pub #ident: bool,
						#[doc = #negated_doc]
						#[arg(long = #negated_long, overrides_with = #name)]
						pub #negated: bool,
					},
					vec![ident.clone(), negated.clone()],
					quote! {
						if #ident {
							::core::option::Option::Some(true)
						} else if #negated {
							::core::option::Option::Some(false)
						} else {
							::core::option::Option::None
						}
					},
					Some(quote!(crate::tui::flag(#description, &mut inputs.#ident)?)),
				)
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
			given: quote! {
				let #ident = crate::tui::Input::new(#given);
			},
			row,
			edit,
			finish,
			scope,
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

	let mut submit = None;
	for attr in attrs.iter().filter(|attr| attr.path().is_ident("command")) {
		attr.parse_nested_meta(|meta| {
			if meta.path.is_ident("submit") {
				submit = Some(meta.value()?.parse::<LitStr>()?.value());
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
	let field_names = fields
		.named
		.iter()
		.map(|field| &field.ident)
		.collect::<Vec<_>>();

	Ok(quote! {
		#[doc = #args_doc]
		#[derive(Debug, Clone, ::clap::Args)]
		#vis struct #args_ident {
			#(#arg_fields)*
			#[doc = " Open the form to set the inputs, even when they are all provided"]
			#[arg(long = "interactive")]
			pub interactive: bool,
			#[doc = " The flags of the command's context"]
			#[command(flatten)]
			pub context_flags: <#context as crate::context::Context>::Flags,
		}

		#[doc = #inputs_doc]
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
				back: bool,
			) -> ::core::result::Result<(), crate::error::AppError> {
				match index {
					#(#edits)*
					_ => {}
				}

				::core::result::Result::Ok(())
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
				let Self { #(#arg_names,)* interactive, context_flags } = self;

				<<#ident as crate::command::Command>::Output as crate::command::CommandResult>::supports(
					global_args.output,
				)?;

				let __ctx = <#context as crate::context::Context>::build(
					context_flags,
					crate::context::LocalContext::new(state, global_args.output, interactive)?,
				)
				.await?;

				#(#givens)*
				let mut __inputs = #inputs_ident { #(#field_names,)* };

				crate::tui::form::<#ident>(&mut __inputs, &__ctx, &__ctx).await?;

				let __output = crate::command::Command::execute(
					#ident { #(#field_names: #finishes,)* },
					&__ctx,
				)
				.await?;

				::core::result::Result::Ok(crate::command::CommandResult::into_untyped(__output))
			}
		}
	})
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
