use convert_case::{Case, Casing};
use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{
	Attribute,
	Data,
	DataEnum,
	DeriveInput,
	Error,
	Fields,
	Ident,
	Path,
	Type,
	parse_macro_input,
	parse_quote,
	spanned::Spanned,
};

use super::{Input, Kind, Tui, args_debug, description, is_patch, refuse, tui_attr};

/// A field of a group, which is one flag however many variants declare it
struct Member {
	/// The name of the field
	ident: Ident,
	/// The type of the field, which is the same in every variant
	ty: Type,
	/// The `tui` attribute of the field, which is the same in every variant
	tui: Attribute,
	/// Whether it is a `flag`
	flag: bool,
	/// The variants that declare the field, by their place in the enum, each
	/// with what it says the field is for
	declared: Vec<(usize, String)>,
}

/// Provides a derive macro for the `Group` trait.
pub fn parse(input: TokenStream) -> TokenStream {
	let input = parse_macro_input!(input as DeriveInput);

	expand(input)
		.unwrap_or_else(Error::into_compile_error)
		.into()
}

/// Generates the variants, the flags and the inputs of a group, and how it is
/// filled in
fn expand(input: DeriveInput) -> Result<TokenStream2, Error> {
	let DeriveInput {
		attrs,
		vis,
		ident,
		data,
		..
	} = input;

	let Data::Enum(DataEnum { variants, .. }) = data else {
		return Err(Error::new(ident.span(), "expected an enum"));
	};

	let heading = description(&attrs);
	if heading.is_empty() {
		return Err(Error::new(
			ident.span(),
			"expected a doc comment, which heads the flags of the group in `--help`",
		));
	}

	let variant_ident = format_ident!("{ident}Variant");
	let args_ident = format_ident!("{ident}Args");
	let inputs_ident = format_ident!("{ident}Inputs");

	let mut members = Vec::<Member>::new();
	let mut context = None::<Path>;
	let mut names = Vec::new();
	let mut variant_names = Vec::new();
	let mut missing_arms = Vec::new();
	let mut ask_arms = Vec::new();
	let mut finish_arms = Vec::new();

	for (index, variant) in variants.iter().enumerate() {
		let name = &variant.ident;

		let fields = match &variant.fields {
			Fields::Named(fields) => fields.named.iter().collect::<Vec<_>>(),
			Fields::Unit => Vec::new(),
			Fields::Unnamed(fields) => {
				return Err(Error::new(fields.span(), "expected named fields"));
			}
		};

		let kebab = name.to_string().to_case(Case::Kebab);
		let docs = variant
			.attrs
			.iter()
			.filter(|attr| attr.path().is_ident("doc"));

		variant_names.push(quote! {
			#(#docs)*
			#[value(name = #kebab)]
			#name,
		});
		names.push(kebab);

		let mut missing = Vec::new();
		let mut asks = Vec::new();
		let mut finishes = Vec::new();

		for field in fields {
			let Some(field_ident) = &field.ident else {
				return Err(Error::new(field.span(), "expected a named field"));
			};

			refuse(
				(field_ident == "variant").then_some(field_ident),
				"`variant` is what the inputs of a group call the variant that is picked",
			)?;

			let attr = tui_attr(field)?;
			let Tui {
				kind,
				positional,
				scope,
				env,
				..
			} = attr.parse_args::<Tui>()?;

			refuse(
				is_patch(&field.ty).then_some(&field.ty),
				"a variant of a group can't hold a patch",
			)?;
			refuse(
				matches!(
					kind,
					Kind::Map | Kind::FileMap | Kind::List(_) | Kind::Group | Kind::Struct
				)
				.then_some(attr),
				"a variant of a group can't hold a `map`, a `list`, a `group` or a `struct`",
			)?;
			refuse(
				positional.then_some(attr),
				"an input of a variant of a group can't be positional",
			)?;
			refuse(
				scope.as_ref(),
				"an input of a variant of a group can't have a `scope`",
			)?;
			refuse(
				env.as_ref(),
				"an input of a variant of a group can't have an `env`",
			)?;

			if let Kind::Search(target) = &kind &&
				context.is_none()
			{
				context = Some(target.clone());
			}

			let declaration = description(&field.attrs);

			match members
				.iter_mut()
				.find(|member| member.ident == *field_ident)
			{
				Some(member) => {
					if member.ty.to_token_stream().to_string() !=
						field.ty.to_token_stream().to_string() ||
						member.tui.to_token_stream().to_string() !=
							attr.to_token_stream().to_string()
					{
						return Err(Error::new(
							field.span(),
							format!(
								"`{field_ident}` has to have the type and the `tui` it has in the \
								 other variants that declare it"
							),
						));
					}

					member.declared.push((index, declaration));
				}
				None => members.push(Member {
					ident: field_ident.clone(),
					ty: field.ty.clone(),
					tui: attr.clone(),
					flag: matches!(kind, Kind::Flag),
					declared: vec![(index, declaration)],
				}),
			}

			let Input {
				missing: field_missing,
				ask,
				finish,
				..
			} = syn::parse2::<Input>(field.to_token_stream())?;

			missing.extend(field_missing);
			asks.extend(ask);
			finishes.push(quote!(#field_ident: #finish));
		}

		missing_arms.push(quote! {
			::core::option::Option::Some(#variant_ident::#name) => {
				#(#missing)*
			}
		});
		ask_arms.push(quote! {
			::core::option::Option::Some(#variant_ident::#name) => {
				#(#asks)*
			}
		});
		finish_arms.push(quote! {
			#variant_ident::#name => Self::#name { #(#finishes,)* },
		});
	}

	let mut arg_fields = Vec::new();
	let mut inputs = Vec::new();
	let mut misplaced = Vec::new();

	for member in &members {
		let Member {
			ident: member_ident,
			ty,
			tui,
			flag,
			declared,
		} = member;

		let help = format!(" {}", help(declared, &names));
		let input = syn::parse2::<Input>(quote! {
			#[doc = #help]
			#tui
			#member_ident: #ty
		})?;

		for mut arg in input.args.iter().cloned() {
			arg.attrs
				.push(parse_quote!(#[arg(help_heading = #heading)]));
			arg_fields.push(arg);
		}

		if declared.len() < names.len() {
			let member_flag = format!(
				"--{}",
				member_ident
					.to_string()
					.trim_start_matches("r#")
					.replace('_', "-")
			);
			let member_arg_names = input.arg_names();
			let present = if *flag {
				quote!([#(#member_arg_names),*].contains(&true))
			} else {
				quote!(#(#member_arg_names.is_some())||*)
			};
			let owners = declared.iter().map(|(index, _)| &variants[*index].ident);

			misplaced.push(quote! {
				if #present && !::core::matches!(__variant, #(#variant_ident::#owners)|*) {
					return ::core::result::Result::Err(crate::tui::misplaced_flag(
						#member_flag,
						__flag,
						&__variant,
					));
				}
			});
		}

		inputs.push(input);
	}

	let arg_names = inputs.iter().flat_map(Input::arg_names).collect::<Vec<_>>();
	let input_fields = inputs.iter().map(|input| &input.field);
	let givens = inputs.iter().map(|input| &input.given);
	let context = match context {
		Some(target) => quote!(<#target as crate::tui::Searchable>::Context),
		None => quote!(crate::context::LocalContext),
	};
	let member_idents = members
		.iter()
		.map(|member| &member.ident)
		.collect::<Vec<_>>();

	let (derives, debug) = args_debug(
		&args_ident,
		inputs
			.iter()
			.flat_map(|input| input.arg_names().map(move |name| (name, input.secret))),
		TokenStream2::new(),
	);

	let heading_doc = format!(" What the flags of [`{ident}`] are headed with in `--help`");
	let new_doc = format!(
		" Turns what was parsed into the inputs of [`{ident}`]. `__flag` is the flag the variant \
		 is given with. A flag that only belongs to other variants than the one that was given is \
		 refused."
	);
	let variant_doc = format!(" Which variant of [`{ident}`] is picked");
	let args_doc = format!(" The flags of the variants of [`{ident}`]");
	let inputs_doc = format!(" The inputs of [`{ident}`] while they are being filled in");

	Ok(quote! {
		#[doc = #variant_doc]
		#[derive(Debug, Clone, Copy, PartialEq, Eq, ::clap::ValueEnum)]
		#vis enum #variant_ident {
			#(#variant_names)*
		}

		#[doc = #args_doc]
		#[derive(#derives, ::clap::Args)]
		#vis struct #args_ident {
			#(#arg_fields,)*
		}

		#debug

		impl #args_ident {
			#[doc = #heading_doc]
			pub const HEADING: &'static str = #heading;
		}

		#[doc = #inputs_doc]
		#[derive(Clone)]
		#vis struct #inputs_ident {
			/// The variant that is picked
			pub variant: crate::tui::Input<#variant_ident>,
			#(#input_fields)*
		}

		impl #inputs_ident {
			#[doc = #new_doc]
			#[allow(unused_variables)]
			pub async fn new(
				__ctx: &<#ident as crate::tui::Group>::Context,
				__flag: &'static str,
				__variant: ::core::option::Option<#variant_ident>,
				__args: #args_ident,
			) -> ::core::result::Result<Self, crate::error::AppError> {
				let #args_ident { #(#arg_names,)* } = __args;

				if let ::core::option::Option::Some(__variant) = __variant {
					#(#misplaced)*
				}

				#(#givens)*

				::core::result::Result::Ok(Self {
					variant: crate::tui::Input::new(__variant),
					#(#member_idents,)*
				})
			}
		}

		impl crate::tui::Group for #ident {
			type Context = #context;
			type Inputs = #inputs_ident;

			#[allow(unused_mut, unused_variables)]
			fn missing(
				inputs: &Self::Inputs,
				flag: &str,
				description: &str,
				required: bool,
			) -> ::std::vec::Vec<crate::error::MissingFlag> {
				let mut __missing = ::std::vec::Vec::new();

				match inputs.variant.get() {
					#(#missing_arms)*
					::core::option::Option::None => {
						let __given = ::core::iter::empty::<bool>()
							#(.chain([inputs.#member_idents.is_given()]))*
							.any(|given| given);

						if required || __given {
							__missing.push(crate::error::MissingFlag {
								flag: ::std::string::ToString::to_string(flag),
								description: ::std::string::ToString::to_string(description),
							});
						}
					}
				}

				__missing
			}

			#[allow(unused_variables)]
			async fn ask(
				inputs: &mut Self::Inputs,
				ctx: &Self::Context,
				description: &str,
				required: bool,
			) -> ::core::result::Result<bool, crate::error::AppError> {
				match inputs.variant.get().copied() {
					#(#ask_arms)*
					::core::option::Option::None => {
						let __given = ::core::iter::empty::<bool>()
							#(.chain([inputs.#member_idents.is_given()]))*
							.any(|given| given);

						if required || __given {
							crate::tui::select(description, &mut inputs.variant)?;

							return ::core::result::Result::Ok(true);
						}
					}
				}

				::core::result::Result::Ok(false)
			}

			#[allow(unused_variables)]
			fn finish(
				__inputs: Self::Inputs,
				__flag: &str,
				__description: &str,
			) -> ::core::result::Result<::core::option::Option<Self>, crate::error::AppError> {
				let ::core::option::Option::Some(__variant) = __inputs.variant.get().copied() else {
					let __given = ::core::iter::empty::<bool>()
						#(.chain([__inputs.#member_idents.is_given()]))*
						.any(|given| given);

					if __given {
						return crate::tui::Input::new(::core::option::Option::None)
							.require(__flag, __description)
							.map(::core::option::Option::Some);
					}

					return ::core::result::Result::Ok(::core::option::Option::None);
				};

				::core::result::Result::Ok(::core::option::Option::Some(match __variant {
					#(#finish_arms)*
				}))
			}
		}
	})
}

/// What `--help` says a field of a group is for. It is what each variant
/// that declares the field says it is for, followed by the variants that say
/// so, as they are written on the command line. `names` holds those for
/// every variant, in the order of the enum. A field that every variant
/// declares, and says the same of, is left as that alone.
fn help(declared: &[(usize, String)], names: &[String]) -> String {
	let mut parts = Vec::<(&str, Vec<&str>)>::new();

	for (index, description) in declared {
		match parts
			.iter_mut()
			.find(|(existing, _)| *existing == description.as_str())
		{
			Some((_, variants)) => variants.push(names[*index].as_str()),
			None => parts.push((description.as_str(), vec![names[*index].as_str()])),
		}
	}

	if let [(description, _)] = parts.as_slice() &&
		declared.len() == names.len()
	{
		return description.to_string();
	}

	parts
		.into_iter()
		.map(|(description, variants)| format!("{description} (for `{}`)", variants.join("`, `")))
		.collect::<Vec<_>>()
		.join("; ")
}
