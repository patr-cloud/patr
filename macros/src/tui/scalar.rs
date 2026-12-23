use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{Error, parse_quote, spanned::Spanned};

use super::{Input, Kind, Spec, Tui, edit_copy, is_bool, is_confirmation, option_inner};

/// Generates the code of an input that holds a single value: a `text`, a
/// `number`, a `secret`, a `flag`, a `select`, a `file` or a `search`, or the
/// `Patch` of one
pub(super) fn scalar(spec: &Spec) -> Result<Input, Error> {
	let Spec {
		ident,
		ty,
		inner,
		description,
		name,
		long,
		flag,
		at,
		ctx,
		tui,
		..
	} = spec;
	let Tui {
		kind,
		short,
		scope,
		env,
		default,
		validate,
		..
	} = tui;
	let patch = spec.patch.is_some();

	let target = if patch {
		quote!(&mut __input)
	} else {
		quote!(&mut inputs.#ident)
	};
	let optional = |extra: TokenStream2| vec![spec.arg(extra, quote!(Option<#inner>))];
	let prompt = |function: &str| {
		let function = format_ident!("{function}");

		Some(quote!(crate::tui::#function(#description, #target)?))
	};

	let (mut args, given, edit) = match kind {
		Kind::Text => (optional(quote!()), quote!(#ident), prompt("text")),
		Kind::Secret => (
			optional(quote!(, hide_env_values = true)),
			quote!(#ident),
			prompt("secret"),
		),
		Kind::Select => (
			optional(quote!(, value_enum)),
			quote!(#ident),
			prompt("select"),
		),
		Kind::File => (
			optional(quote!(, value_hint = ::clap::ValueHint::FilePath)),
			quote!(#ident),
			prompt("file"),
		),
		Kind::Number => {
			let (given, validate) = match validate {
				Some(validate) => (
					quote! {
						#ident
							.map(|value| #validate(&value).map(|()| value))
							.transpose()
							.map_err(|error| error.for_flag(#at))?
					},
					quote!(::core::option::Option::Some(#validate)),
				),
				None => (quote!(#ident), quote!(::core::option::Option::None)),
			};

			(
				optional(quote!()),
				given,
				Some(quote!(crate::tui::number(#description, #target, #validate)?)),
			)
		}
		Kind::Search(resource) => {
			let resolve = |within: TokenStream2| {
				quote! {
					::core::option::Option::Some(
						crate::tui::resolve::<#resource>(#ctx, #within, &value)
							.await
							.map_err(|error| error.for_flag(#at))?,
					)
				}
			};
			let search = |within: TokenStream2| {
				quote! {
					crate::tui::search::<#resource>(ctx, #within, #description, #target, back)
						.await?
				}
			};

			let (given, edit) = match scope {
				Some(scope) => {
					let (resolved, searched) = (resolve(quote!(scope)), search(quote!(scope)));

					(
						quote! {
							match (#ident, #scope.get()) {
								(
									::core::option::Option::Some(value),
									::core::option::Option::Some(scope),
								) => #resolved,
								_ => ::core::option::Option::None,
							}
						},
						quote! {
							match inputs.#scope.get() {
								::core::option::Option::Some(scope) => {
									#searched
								}
								::core::option::Option::None => false,
							}
						},
					)
				}
				None => {
					let resolved = resolve(quote!(&()));

					(
						quote! {
							match #ident {
								::core::option::Option::Some(value) => #resolved,
								::core::option::Option::None => ::core::option::Option::None,
							}
						},
						search(quote!(&())),
					)
				}
			};

			(
				vec![spec.arg(quote!(), quote!(Option<String>))],
				given,
				Some(edit),
			)
		}
		Kind::Flag if is_bool(ty) && default.is_none() => (
			vec![spec.arg(quote!(), quote!(bool))],
			quote!(#ident.then_some(true)),
			Some(quote!(crate::tui::toggle(#target))),
		),
		Kind::Flag if is_confirmation(ty) => {
			let confirmation_flag = short
				.as_ref()
				.map(|short| format!("-{}", short.value()))
				.unwrap_or_else(|| format!("--{long}"));

			(
				vec![spec.arg(quote!(), quote!(bool))],
				quote! {
					::core::option::Option::Some(crate::context::Confirmation {
						given: #ident,
						flag: #confirmation_flag,
					})
				},
				None,
			)
		}
		Kind::Flag if is_bool(inner) => {
			let (negated, negated_long, _) = spec.beside("no");
			let negated_name = negated.to_string();
			let negated_doc = format!(" The opposite of `--{long}`");

			let (switch, value) = match env {
				Some(_) => (
					spec.arg(
						quote! {
							,
							overrides_with = #negated_name,
							num_args = 0..=1,
							require_equals = true,
							default_missing_value = "true",
							value_parser = ::clap::builder::BoolishValueParser::new()
						},
						quote!(Option<bool>),
					),
					quote!(#ident),
				),
				None => (
					spec.arg(quote!(, overrides_with = #negated_name), quote!(bool)),
					quote!(#ident.then_some(true)),
				),
			};

			(
				vec![
					switch,
					parse_quote! {
						#[doc = #negated_doc]
						#[arg(long = #negated_long, overrides_with = #name)]
						pub #negated: bool
					},
				],
				quote! {
					if #negated {
						::core::option::Option::Some(false)
					} else {
						#value
					}
				},
				Some(quote!(crate::tui::toggle(#target))),
			)
		}
		_ => {
			return Err(Error::new(
				ty.span(),
				"a `flag` is a `bool`, an `Option<bool>` or a `Confirmation`",
			));
		}
	};

	let required = option_inner(ty).is_none() && !is_bool(ty) && !patch;
	let row = edit.is_some().then(|| {
		let value = match kind {
			_ if is_bool(ty) => quote! {
				::core::option::Option::Some(
					inputs.#ident.get().copied().unwrap_or_default().to_string(),
				)
			},
			Kind::Secret => quote!(inputs.#ident.get().map(|_| "***".to_string())),
			Kind::Select => quote! {
				inputs
					.#ident
					.get()
					.and_then(::clap::ValueEnum::to_possible_value)
					.map(|choice| choice.get_name().to_string())
			},
			Kind::File => quote!(inputs.#ident.get().map(|path| path.display().to_string())),
			_ => quote!(inputs.#ident.shown()),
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

	if patch {
		let (clear, clear_long, clear_flag) = spec.beside("clear");
		let clear_doc = format!(" Unset `--{long}`");
		let unsettable = matches!(kind, Kind::Text | Kind::File);

		args.push(parse_quote! {
			#[doc = #clear_doc]
			#[arg(long = #clear_long)]
			pub #clear: bool
		});

		return Ok(Input {
			args,
			field: spec.field(quote!(crate::tui::PatchInput<crate::tui::Input<#inner>>)),
			given: quote! {
				let #ident = {
					let __input = crate::tui::Input::new(#given);
					let __set = __input.is_given();

					crate::tui::PatchInput::new(__input, __set, #clear, #flag, #clear_flag)?
				};
			},
			row,
			edit: edit.map(|edit| {
				edit_copy(
					ident,
					quote!(__input),
					quote!(::core::ops::Deref::deref(&inputs.#ident)),
					quote! {
						let __unset = if #unsettable || __input.get().is_none() {
							::core::option::Option::Some(false)
						} else {
							crate::tui::unset(#flag)?
						};
						let __changed = match __unset {
							::core::option::Option::Some(true) => {
								__input.clear();

								true
							}
							::core::option::Option::Some(false) => #edit,
							::core::option::Option::None => false,
						};
					},
					quote!(__input),
				)
			}),
			finish: quote! {
				__inputs
					.#ident
					.finish(|__input| ::core::result::Result::Ok(__input.into_value()))?
			},
			..Default::default()
		});
	}

	Ok(Input {
		args,
		items: None,
		field: spec.field(quote!(crate::tui::Input<#inner>)),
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
		finish: if is_bool(ty) {
			quote!(__inputs.#ident.into_value().unwrap_or_default())
		} else {
			spec.finish(required)
		},
		scope: scope.clone(),
		secret: matches!(kind, Kind::Secret),
	})
}
