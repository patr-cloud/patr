use convert_case::{Case, Casing};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Error, parse_quote, spanned::Spanned};

use super::{Input, Spec, group_type, option_inner};

/// Generates the code of a `group`
pub(super) fn group(spec: &Spec) -> Result<Input, Error> {
	let Spec {
		ident,
		ty,
		inner,
		description,
		name,
		long,
		flag,
		..
	} = spec;

	let required = option_inner(ty).is_none();
	let group = quote!(<#inner as crate::tui::Group>);
	let group_variant = group_type(inner, "Variant")?;
	let group_args = group_type(inner, "Args")?;
	let group_inputs = group_type(inner, "Inputs")?;
	let flags = format_ident!("{name}_flags");
	let flags_doc = format!(" The flags of what `--{long}` picks");

	Ok(Input {
		args: vec![
			spec.arg(
				quote!(, value_enum, help_heading = #group_args::HEADING),
				quote!(Option<#group_variant>),
			),
			parse_quote! {
				#[doc = #flags_doc]
				#[command(flatten)]
				pub #flags: #group_args
			},
		],
		field: spec.field(quote!(#group_inputs)),
		given: quote! {
			let #ident = #group_inputs::new(&__ctx, #flag, #ident, #flags).await?;
		},
		missing: Some(quote! {
			__missing.extend(#group::missing(&inputs.#ident, #flag, #description, #required));
		}),
		ask: Some(quote! {
			if #group::ask(&mut inputs.#ident, ctx, #description, #required).await? {
				return ::core::result::Result::Ok(true);
			}
		}),
		finish: finish(
			spec,
			quote!(#group::finish(__inputs.#ident, #flag, #description)?),
			required,
		),
		..Default::default()
	})
}

/// Generates the code of a `struct`, or of the `Patch` of one
pub(super) fn structure(spec: &Spec) -> Result<Input, Error> {
	let Spec {
		ident,
		ty,
		inner,
		docs,
		description,
		name,
		long,
		flag,
		..
	} = spec;
	let patch = spec.patch.is_some();

	let required = option_inner(ty).is_none() && !patch;
	let named = |_| Error::new(inner.span(), "a `struct` is named by its path");
	let tui_struct = quote!(<#inner as crate::tui::TuiStruct>);
	let struct_args = group_type(inner, "Args").map_err(named)?;
	let struct_inputs = group_type(inner, "Inputs").map_err(named)?;
	let flags = format_ident!("{}Flags", name.to_case(Case::Pascal));
	let flags_doc = format!(" The flags of `{name}`, which all start with `--{long}-`");

	let new = quote!(#struct_inputs::new(&__ctx, #flag, #ident.0).await?);
	let mut args = vec![parse_quote! {
		#(#docs)*
		#[command(flatten)]
		pub #ident: #flags
	}];
	let items = Some(quote! {
		#[doc = #flags_doc]
		#[derive(Debug, Clone)]
		pub struct #flags(pub #struct_args);

		impl ::clap::FromArgMatches for #flags {
			fn from_arg_matches(
				matches: &::clap::ArgMatches,
			) -> ::core::result::Result<Self, ::clap::Error> {
				<Self as ::clap::FromArgMatches>::from_arg_matches_mut(&mut matches.clone())
			}

			fn from_arg_matches_mut(
				matches: &mut ::clap::ArgMatches,
			) -> ::core::result::Result<Self, ::clap::Error> {
				::core::result::Result::Ok(Self(#struct_args::from_matches(matches, #long)))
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
	});

	if !patch {
		return Ok(Input {
			args,
			items,
			field: spec.field(quote!(#struct_inputs)),
			given: quote! {
				let #ident = #new;
			},
			missing: Some(quote! {
				__missing.extend(#tui_struct::missing(&inputs.#ident, #flag, #required));
			}),
			ask: Some(quote! {
				if #tui_struct::ask(&mut inputs.#ident, ctx, #required).await? {
					return ::core::result::Result::Ok(true);
				}
			}),
			finish: finish(
				spec,
				quote!(#tui_struct::finish(__inputs.#ident, #flag, #description, #required)?),
				required,
			),
			..Default::default()
		});
	}

	let (clear, clear_long, clear_flag) = spec.beside("clear");
	let clear_doc = format!(" Unset what the `--{long}-…` flags set");
	let struct_flags = format!("the --{long}-… flags");
	let fields = quote!(::core::ops::Deref::deref(&inputs.#ident));

	args.push(parse_quote! {
		#[doc = #clear_doc]
		#[arg(long = #clear_long, help_heading = #description)]
		pub #clear: bool
	});

	Ok(Input {
		args,
		items,
		field: spec.field(quote!(crate::tui::PatchInput<#struct_inputs>)),
		given: quote! {
			let #ident = {
				let __fields = #new;
				let __set = !::core::matches!(
					#tui_struct::finish(
						::core::clone::Clone::clone(&__fields),
						#flag,
						#description,
						false,
					),
					::core::result::Result::Ok(::core::option::Option::None)
				);

				crate::tui::PatchInput::new(__fields, __set, #clear, #struct_flags, #clear_flag)?
			};
		},
		missing: Some(quote! {
			__missing.extend(#tui_struct::missing(#fields, #flag, false));
		}),
		ask: Some(quote! {
			{
				let mut __fields = ::core::clone::Clone::clone(#fields);

				if #tui_struct::ask(&mut __fields, ctx, false).await? {
					inputs.#ident.set(__fields);

					return ::core::result::Result::Ok(true);
				}
			}
		}),
		finish: quote! {
			__inputs.#ident.finish(|__fields| {
				#tui_struct::finish(__fields, #flag, #description, false)
			})?
		},
		..Default::default()
	})
}

/// Takes the value of a group or a struct out of its inputs. `finish` gives
/// `None` when none of them was set, which is refused when the field is
/// `required`.
fn finish(spec: &Spec, finish: TokenStream2, required: bool) -> TokenStream2 {
	let Spec {
		description, flag, ..
	} = spec;

	if required {
		quote!(crate::tui::Input::new(#finish).require(#flag, #description)?)
	} else {
		finish
	}
}
