use quote::quote;
use syn::{Field, Ident, LitChar, parse_quote};

use super::{Element, Input, Spec, option_inner};

/// Generates the code of a `map` or a `map(file)`, or of the `MapPatch` of
/// one
pub(super) fn map(spec: &Spec) -> Input {
	let Spec {
		ident,
		ty,
		long,
		flag,
		patch,
		tui,
		..
	} = spec;

	let separator = tui.separator.as_ref().map_or('=', LitChar::value);
	let entries = quote! {
		crate::tui::parse_entries(#ident, #separator).map_err(|error| error.for_flag(#flag))?
	};

	let Some(arguments) = patch else {
		return Input {
			args: vec![spec.arg(quote!(), quote!(Vec<String>))],
			field: spec.field(quote!(crate::tui::Input<#ty>)),
			given: quote! {
				let #ident = crate::tui::Input::new(#entries);
			},
			finish: quote!(__inputs.#ident.into_value().unwrap_or_default()),
			..Default::default()
		};
	};

	let (remove, remove_arg, remove_flag) =
		remove(spec, format!(" The keys of `--{long}` to remove"), "KEY");

	Input {
		args: vec![spec.arg(quote!(), quote!(Vec<String>)), remove_arg],
		field: spec.field(quote!(crate::tui::MapPatchInput<#(#arguments),*>)),
		given: quote! {
			let #ident = crate::tui::MapPatchInput::new(
				#entries,
				crate::tui::parse_keys(#remove)
					.map_err(|error| error.for_flag(#remove_flag))?,
				#flag,
				#remove_flag,
			)?;
		},
		finish: quote!(__inputs.#ident.finish()),
		..Default::default()
	}
}

/// Generates the code of a `list` of `element`s, or of the `ListPatch` of
/// one
pub(super) fn list(spec: &Spec, element: &Element) -> Input {
	let Spec {
		ident,
		ty,
		inner,
		description,
		long,
		value_name,
		flag,
		..
	} = spec;
	let patch = spec.patch.is_some();

	let parse = |values: &Ident, flag: &str| match element {
		Element::Text => quote!(crate::tui::parse_items(#values)),
		Element::Search(target) => quote! {
			crate::tui::resolve_items::<#target>(&__ctx, #values)
				.await
				.map_err(|error| error.for_flag(#flag))?
		},
	};
	let (item, prompt) = match element {
		Element::Text => (
			quote!(::std::string::String),
			quote!(crate::tui::text_list(#description, &mut inputs.#ident)?),
		),
		Element::Search(target) => (
			quote!((<#target as crate::tui::Searchable>::Id, ::std::string::String)),
			quote! {
				crate::tui::search_list::<#target>(ctx, #description, &mut inputs.#ident).await?
			},
		),
	};
	let args = spec.arg(quote!(, value_delimiter = ','), quote!(Vec<String>));
	let items = parse(ident, flag);

	if patch {
		let (remove_doc, constructor) = match element {
			Element::Text => (format!(" The items of `--{long}` to remove"), quote!(text)),
			Element::Search(_) => (
				format!(" The items of `--{long}` to remove, by name or ID"),
				quote!(search),
			),
		};
		let (remove, remove_arg, remove_flag) = remove(spec, remove_doc, value_name);
		let removed = parse(&remove, &remove_flag);

		return Input {
			args: vec![args, remove_arg],
			field: spec.field(quote!(crate::tui::ListPatchInput<#item>)),
			given: quote! {
				let #ident = crate::tui::ListPatchInput::#constructor(
					#items,
					#removed,
					#flag,
					#remove_flag,
				)?;
			},
			finish: quote!(__inputs.#ident.finish()),
			..Default::default()
		};
	}

	let required = option_inner(ty).is_none();
	let (missing, ask) = required.then(|| spec.required(prompt)).unzip();

	Input {
		args: vec![args],
		field: spec.field(match element {
			Element::Text => quote!(crate::tui::Input<#inner>),
			Element::Search(_) => quote!(crate::tui::Input<::std::vec::Vec<#item>>),
		}),
		given: quote! {
			let #ident = crate::tui::Input::new(#items);
		},
		missing,
		ask,
		finish: match (element, required) {
			(Element::Text, _) => spec.finish(required),
			(Element::Search(_), true) => quote! {
				__inputs
					.#ident
					.require(#flag, #description)?
					.into_iter()
					.map(|(id, _)| id)
					.collect()
			},
			(Element::Search(_), false) => quote! {
				__inputs
					.#ident
					.into_value()
					.map(|items| items.into_iter().map(|(id, _)| id).collect())
			},
		},
		..Default::default()
	}
}

/// The flag that takes entries or items out of a patch, which is
/// `--remove-<flag>`: the name of its field in the args struct, that field,
/// and how the flag is written on the command line. `doc` is its help, and
/// `value_name` is what `--help` writes its value as.
fn remove(spec: &Spec, doc: String, value_name: &str) -> (Ident, Field, String) {
	let (remove, remove_long, remove_flag) = spec.beside("remove");
	let arg = parse_quote! {
		#[doc = #doc]
		#[arg(long = #remove_long, value_name = #value_name, value_delimiter = ',')]
		pub #remove: Vec<String>
	};

	(remove, arg, remove_flag)
}
