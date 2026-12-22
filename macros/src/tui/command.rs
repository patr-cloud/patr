use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{
	Data,
	DataStruct,
	DeriveInput,
	Error,
	Fields,
	LitBool,
	LitStr,
	Path,
	parse_macro_input,
	spanned::Spanned,
};

use super::{Input, args_debug, description, option_inner};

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
	let items = inputs.iter().filter_map(|input| input.items.as_ref());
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
		#(#items)*

		#[doc = #args_doc]
		#[derive(#derives, ::clap::Args)]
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
