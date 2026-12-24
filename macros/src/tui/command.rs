use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{Data, DataStruct, DeriveInput, Error, Fields, LitBool, Path, parse_macro_input};

use super::{Input, args_debug, is_patch, option_inner};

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

	let mut validate = None;
	let mut form = true;
	for attr in attrs.iter().filter(|attr| attr.path().is_ident("command")) {
		attr.parse_nested_meta(|meta| {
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

		if option_inner(&field.ty).is_some() || is_patch(&field.ty) {
			return Err(Error::new(scope.span(), "a `scope` can't be optional"));
		}
	}

	let args_ident = format_ident!("{ident}Args");
	let args_doc = format!(" The flags of [`{ident}`]");
	let inputs_ident = format_ident!("{ident}Inputs");
	let inputs_doc = format!(" The inputs of [`{ident}`] while they are being filled in");
	let arg_fields = inputs.iter().flat_map(|input| &input.args);
	let items = inputs.iter().filter_map(|input| input.items.as_ref());
	let arg_names = inputs.iter().flat_map(Input::arg_names);
	let input_fields = inputs.iter().map(|input| &input.field);
	let givens = inputs.iter().map(|input| &input.given);
	let missing = inputs.iter().filter_map(|input| input.missing.as_ref());
	let asks = inputs.iter().filter_map(|input| input.ask.as_ref());
	let finishes = inputs.iter().map(|input| &input.finish);
	let validate = validate.iter();
	let field_names = fields
		.named
		.iter()
		.map(|field| &field.ident)
		.collect::<Vec<_>>();

	let command = if form {
		quote!(crate::tui::form::<#ident>(__inputs, &__ctx, &__ctx).await?)
	} else {
		quote!(crate::tui::finish::<#ident>(__inputs)?)
	};

	let (derives, debug) = args_debug(
		&args_ident,
		inputs
			.iter()
			.flat_map(|input| input.arg_names().map(move |name| (name, input.secret))),
		quote!(.field("context_flags", &self.context_flags)),
	);

	Ok(quote! {
		#(#items)*

		#[doc = #args_doc]
		#[derive(#derives, ::clap::Args)]
		#vis struct #args_ident {
			#(#arg_fields,)*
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

			#[allow(unused_mut, unused_variables)]
			fn missing(inputs: &Self::Inputs) -> ::std::vec::Vec<crate::error::MissingFlag> {
				let mut __missing = ::std::vec::Vec::new();

				#(#missing)*

				__missing
			}

			#[allow(unused_variables)]
			async fn ask(
				inputs: &mut Self::Inputs,
				ctx: &#context,
			) -> ::core::result::Result<bool, crate::error::AppError> {
				#(#asks)*

				::core::result::Result::Ok(false)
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
				let Self { #(#arg_names,)* context_flags } = self;

				<<#ident as crate::command::Command>::Output as crate::command::CommandResult>::supports(
					global_args.output,
				)?;

				let __ctx = <#context as crate::context::Context>::build(
					context_flags,
					crate::context::LocalContext::new(state, global_args.output),
				)
				.await?;

				#(#givens)*
				let mut __inputs = #inputs_ident { #(#field_names,)* };

				<#ident as crate::command::Command>::prepare(&mut __inputs, &__ctx).await?;

				let __command = #command;

				let __output = crate::command::Command::execute(__command, &__ctx).await?;

				crate::command::CommandResult::print(__output, global_args.output).await
			}
		}
	})
}
