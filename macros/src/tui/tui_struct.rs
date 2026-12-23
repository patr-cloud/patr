use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
	Data,
	DataStruct,
	DeriveInput,
	Error,
	Fields,
	Path,
	parse_macro_input,
	spanned::Spanned,
};

use super::{
	Input,
	Kind,
	Tui,
	args_debug,
	description,
	is_bool,
	is_patch,
	option_inner,
	refuse,
	tui_attr,
};

/// Provides a derive macro for the `TuiStruct` trait.
pub fn parse(input: TokenStream) -> TokenStream {
	let input = parse_macro_input!(input as DeriveInput);

	expand(input)
		.unwrap_or_else(Error::into_compile_error)
		.into()
}

/// Generates the flags and the inputs of a struct of inputs, and how it is
/// filled in
fn expand(input: DeriveInput) -> Result<TokenStream2, Error> {
	let DeriveInput {
		vis, ident, data, ..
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

	let args_ident = format_ident!("{ident}Args");
	let inputs_ident = format_ident!("{ident}Inputs");

	let mut context = None::<Path>;
	let mut field_idents = Vec::new();
	let mut arg_fields = Vec::new();
	let mut secrets = Vec::new();
	let mut flags = Vec::new();
	let mut reads = Vec::new();
	let mut input_fields = Vec::new();
	let mut givens = Vec::new();
	let mut sets = Vec::new();
	let mut labels = Vec::new();
	let mut rows = Vec::new();
	let mut edits = Vec::new();
	let mut resets = Vec::new();
	let mut finishes = Vec::new();

	for field in &fields.named {
		let Some(field_ident) = &field.ident else {
			return Err(Error::new(field.span(), "expected a named field"));
		};

		let attr = tui_attr(field)?;
		let Tui {
			kind,
			positional,
			short,
			aliases,
			scope,
			env,
			default,
			..
		} = attr.parse_args::<Tui>()?;
		let ty = &field.ty;

		refuse(
			is_patch(ty).then_some(ty),
			"a struct of inputs can't hold a patch",
		)?;
		refuse(
			matches!(
				kind,
				Kind::Map | Kind::FileMap | Kind::List(_) | Kind::Group | Kind::Struct
			)
			.then_some(attr),
			"a struct of inputs can't hold a `map`, a `list`, a `group` or a `struct`",
		)?;
		refuse(
			positional.then_some(attr),
			"an input of a struct of inputs can't be positional",
		)?;
		refuse(
			short.as_ref(),
			"an input of a struct of inputs can't have a `short`, which can't be prefixed",
		)?;
		refuse(
			aliases.first(),
			"an input of a struct of inputs can't have an `alias`",
		)?;
		refuse(
			scope.as_ref(),
			"an input of a struct of inputs can't have a `scope`",
		)?;
		refuse(
			env.as_ref(),
			"an input of a struct of inputs can't have an `env`",
		)?;
		refuse(
			(matches!(kind, Kind::Flag) && !is_bool(option_inner(ty).unwrap_or(ty))).then_some(ty),
			"a `flag` of a struct of inputs is a `bool` or an `Option<bool>`",
		)?;

		if let Kind::Search(target) = &kind &&
			context.is_none()
		{
			context = Some(target.clone());
		}

		let Input {
			args,
			field: input_field,
			given,
			row,
			edit,
			finish,
			secret,
			..
		} = Input::new(field, true)?;

		let (Some(row), Some(edit)) = (row, edit) else {
			return Err(Error::new(
				field.span(),
				"expected an input with a row on the form",
			));
		};

		let help = description(&field.attrs);
		let name = field_ident.to_string().trim_start_matches("r#").to_string();
		let value_name = name.to_uppercase();
		let label = name.replace('_', " ");
		let own = format!("{{}}-{}", name.replace('_', "-"));
		let negated = format!("no-{own}");
		let negated_help = format!("The opposite of `--{own}`");

		let pair = args.len() > 1;

		for (position, mut arg) in args.into_iter().enumerate() {
			arg.attrs.retain(|attr| attr.path().is_ident("doc"));

			let arg_ident = &arg.ident;
			let (id, other, help) = if position == 0 {
				(&own, &negated, quote!(#help))
			} else {
				(
					&negated,
					&own,
					quote!(::std::format!(#negated_help, __prefix)),
				)
			};

			if is_bool(&arg.ty) {
				let overrides =
					pair.then(|| quote!(.overrides_with(::std::format!(#other, __prefix))));

				flags.push(quote! {
					::clap::Arg::new(::std::format!(#id, __prefix))
						.long(::std::format!(#id, __prefix))
						.help(#help)
						.help_heading(__heading)
						.action(::clap::ArgAction::SetTrue)
						#overrides
				});
				reads.push(quote! {
					#arg_ident: __matches.get_flag(&::std::format!(#id, __prefix))
				});
			} else {
				let Some(value) = option_inner(&arg.ty) else {
					return Err(Error::new(arg.ty.span(), "expected an `Option`"));
				};
				let hint = matches!(kind, Kind::File)
					.then(|| quote!(.value_hint(::clap::ValueHint::FilePath)));

				flags.push(quote! {
					::clap::Arg::new(::std::format!(#id, __prefix))
						.long(::std::format!(#id, __prefix))
						.value_name(#value_name)
						.help(#help)
						.help_heading(__heading)
						.action(::clap::ArgAction::Set)
						.value_parser(::clap::value_parser!(#value))
						#hint
				});
				reads.push(quote! {
					#arg_ident: __matches.remove_one::<#value>(&::std::format!(#id, __prefix))
				});
			}

			secrets.push(secret);
			arg_fields.push(arg);
		}

		givens.push(given);

		sets.push(
			if default.is_some() {
				quote!(inputs.#field_ident.is_given())
			} else if is_bool(ty) {
				quote!(inputs.#field_ident.get().copied().unwrap_or_default())
			} else {
				quote!(inputs.#field_ident.get().is_some())
			},
		);

		resets.push(match &default {
			Some(default) => quote! {
				inputs.#field_ident = crate::tui::Input::new(::core::option::Option::None);
				inputs.#field_ident.fill(#default);
			},
			None => quote! {
				inputs.#field_ident.clear();
			},
		});

		rows.push(quote! {
			{
				let row = #row;

				crate::tui::Row {
					flag: ::std::format!(#own, flag),
					required: row.required && (required || set),
					..row
				}
			}
		});
		edits.push(edit);

		finishes.push(quote!(#field_ident: #finish));
		field_idents.push(field_ident);
		input_fields.push(input_field);
		labels.push(label);
	}

	let context = match context {
		Some(target) => quote!(<#target as crate::tui::Searchable>::Context),
		None => quote!(crate::context::LocalContext),
	};
	let set = quote! {
		::core::iter::empty::<bool>()
			#(.chain([#sets]))*
			.any(|set| set)
	};
	let children = (0..edits.len()).collect::<Vec<_>>();

	let arg_names = arg_fields
		.iter()
		.filter_map(|arg| arg.ident.as_ref())
		.collect::<Vec<_>>();
	let (derives, debug) = args_debug(
		&args_ident,
		arg_names.iter().copied().zip(secrets),
		TokenStream2::new(),
	);

	let args_doc = format!(" The flags of [`{ident}`], before they are prefixed");
	let augment_doc = format!(
		" Adds the flags of [`{ident}`] to a command, each with `__prefix` and a `-` before its \
		 name, under `__heading` in `--help`"
	);
	let from_matches_doc = format!(
		" Takes what was given to the flags of [`{ident}`] that were added with `__prefix`"
	);
	let inputs_doc = format!(" The inputs of [`{ident}`] while they are being filled in");
	let new_doc = format!(
		" Turns what was parsed into the inputs of [`{ident}`]. `__flag` is what its flags start \
		 with, as it is written on the command line."
	);

	Ok(quote! {
		#[doc = #args_doc]
		#[derive(#derives)]
		#vis struct #args_ident {
			#(#arg_fields,)*
		}

		#debug

		impl #args_ident {
			#[doc = #augment_doc]
			pub fn augment(
				__cmd: ::clap::Command,
				__prefix: &str,
				__heading: &'static str,
			) -> ::clap::Command {
				__cmd #(.arg(#flags))*
			}

			#[doc = #from_matches_doc]
			#[allow(unused_variables)]
			pub fn from_matches(__matches: &mut ::clap::ArgMatches, __prefix: &str) -> Self {
				Self { #(#reads,)* }
			}
		}

		#[doc = #inputs_doc]
		#[derive(Clone)]
		#vis struct #inputs_ident {
			#(#input_fields)*
		}

		impl #inputs_ident {
			#[doc = #new_doc]
			#[allow(unused_variables)]
			pub async fn new(
				__ctx: &<#ident as crate::tui::TuiStruct>::Context,
				__flag: &'static str,
				__args: #args_ident,
			) -> ::core::result::Result<Self, crate::error::AppError> {
				let #args_ident { #(#arg_names,)* } = __args;

				#(#givens)*

				::core::result::Result::Ok(Self { #(#field_idents,)* })
			}
		}

		impl crate::tui::TuiStruct for #ident {
			type Context = #context;
			type Inputs = #inputs_ident;

			#[allow(unused_variables)]
			fn row(
				inputs: &Self::Inputs,
				flag: &'static str,
				description: &'static str,
				required: bool,
			) -> crate::tui::Row {
				let set = #set;
				let children = ::std::vec![#(#rows,)*];

				crate::tui::Row {
					flag: flag.to_string(),
					description,
					value: set.then(|| {
						[#(#labels,)*]
							.into_iter()
							.zip(&children)
							.filter_map(|(label, row): (&str, &crate::tui::Row)| {
								row.value
									.as_ref()
									.map(|value| ::std::format!("{} {}", label, value))
							})
							.collect::<::std::vec::Vec<_>>()
							.join(", ")
					}),
					required: false,
					needs: ::core::option::Option::None,
					children,
				}
			}

			#[allow(unused_variables)]
			async fn edit(
				inputs: &mut Self::Inputs,
				ctx: &Self::Context,
				description: &str,
				required: bool,
				child: ::core::option::Option<usize>,
				back: bool,
			) -> ::core::result::Result<bool, crate::error::AppError> {
				let ::core::option::Option::Some(child) = child else {
					if !required && #set {
						let shown = <Self as crate::tui::TuiStruct>::row(inputs, "", "", required)
							.value
							.unwrap_or_default();
						let mut remove = crate::tui::Input::new(::core::option::Option::None);

						if !crate::tui::flag(&::std::format!("Remove `{}`?", shown), &mut remove)? ||
							remove.get() != ::core::option::Option::Some(&true)
						{
							return ::core::result::Result::Ok(false);
						}

						#(#resets)*

						return ::core::result::Result::Ok(true);
					}

					#(
						if !#edits {
							return ::core::result::Result::Ok(false);
						}
					)*

					return ::core::result::Result::Ok(true);
				};

				match child {
					#(#children => ::core::result::Result::Ok(#edits),)*
					_ => ::core::result::Result::Ok(false),
				}
			}

			#[allow(unused_variables)]
			fn finish(
				__inputs: Self::Inputs,
				__flag: &str,
				__description: &str,
				__required: bool,
			) -> ::core::result::Result<::core::option::Option<Self>, crate::error::AppError> {
				let __set = {
					let inputs = &__inputs;

					#set
				};

				if !__required && !__set {
					return ::core::result::Result::Ok(::core::option::Option::None);
				}

				::core::result::Result::Ok(::core::option::Option::Some(Self {
					#(#finishes,)*
				}))
			}
		}
	})
}
