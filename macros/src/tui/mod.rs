use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use syn::{
	Attribute,
	Error,
	Expr,
	ExprLit,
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
	Type,
	parse::{Parse, ParseStream},
	parse_quote,
	spanned::Spanned,
};

/// Parses `#[tui(…)]`, and refuses the modifiers a kind can't have.
mod attribute;
/// The inputs that hold several values: a `map` and a `list`, and the patch of
/// either.
mod collection;
/// A derive macro that turns a struct into a command of the CLI.
mod command;
/// The inputs that are made of other inputs: a `group` and a `struct`, and
/// the patch of a `struct`.
mod nested;
/// The inputs that hold a single value: a `text`, a `number`, a `secret`, a
/// `flag`, a `select`, a `file` and a `search`, and the patch of one.
mod scalar;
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

/// The code generated for one field
#[derive(Default)]
struct Input {
	/// The fields it adds to the args struct
	args: Vec<Field>,
	/// The items it adds beside the args struct
	items: Option<TokenStream2>,
	/// The field it adds to the inputs struct
	field: TokenStream2,
	/// Turns what was parsed into the input of the field
	given: TokenStream2,
	/// Adds it to `__missing` when it is required and has no value, if it
	/// can be
	missing: Option<TokenStream2>,
	/// Asks for it when it is required and has no value, and then returns
	/// that it did, if it can be
	ask: Option<TokenStream2>,
	/// Takes the value of the field out of its input
	finish: TokenStream2,
	/// The field whose value scopes the lookup of this one
	scope: Option<Ident>,
	/// Whether its value is never shown
	secret: bool,
}

/// What the code of a field is generated from, which is the same for every
/// kind of input
struct Spec<'a> {
	/// The name of the field
	ident: &'a Ident,
	/// The type of the field
	ty: &'a Type,
	/// The type of the value of the field: the `T` of an `Option<T>` or a
	/// `Patch<T>`, or the type of the field itself
	inner: &'a Type,
	/// The doc comment of the field
	docs: Vec<&'a Attribute>,
	/// The first paragraph of that doc comment, on one line
	description: String,
	/// The name of the field, as it is written
	name: String,
	/// The name of the field, as its flag is written
	long: String,
	/// The name of the field, as `--help` writes the value of its flag
	value_name: String,
	/// What names the input in `#[arg(…)]`
	arg: TokenStream2,
	/// How the input is written on the command line
	flag: String,
	/// How the input is written on the command line, where what was parsed
	/// is turned into the input and where its value is taken out
	at: TokenStream2,
	/// The context, where what was parsed is turned into the input
	ctx: TokenStream2,
	/// The types the field is a patch of, when its type is a patch type
	patch: Option<Vec<&'a Type>>,
	/// What `#[tui(…)]` says about the field
	tui: Tui,
}

impl Parse for Input {
	fn parse(input: ParseStream) -> Result<Self, Error> {
		Self::new(&input.call(Field::parse_named)?, false)
	}
}

impl Input {
	/// Generates the code of a field. A `prefixed` field is one of a struct
	/// of inputs: its flag starts with what the struct is given as, which is
	/// only known as `__flag` where the code runs, and so is the context it
	/// is looked up in, as a reference.
	fn new(field: &Field, prefixed: bool) -> Result<Self, Error> {
		let Some(ident) = &field.ident else {
			return Err(Error::new(field.span(), "expected a named field"));
		};

		let attr = tui_attr(field)?;
		refuse(
			field
				.attrs
				.iter()
				.filter(|attr| attr.path().is_ident("tui"))
				.nth(1),
			"expected a single `tui` attribute",
		)?;
		let tui = attr.parse_args::<Tui>()?;
		let kind = &tui.kind;
		let ty = &field.ty;

		let name = ident.to_string().trim_start_matches("r#").to_string();
		let long = name.replace('_', "-");
		let value_name = name.to_uppercase();

		let (arg, flag) = if tui.positional {
			(quote!(value_name = #value_name), format!("<{value_name}>"))
		} else {
			let (short, aliases, env) = (tui.short.iter(), &tui.aliases, tui.env.iter());
			(
				quote!(long = #long #(, short = #short)* #(, alias = #aliases)* #(, env = #env)*),
				format!("--{long}"),
			)
		};
		let (at, ctx) = if prefixed {
			let own = format!("{{}}-{long}");
			(quote!(&::std::format!(#own, __flag)), quote!(__ctx))
		} else {
			(quote!(#flag), quote!(&__ctx))
		};

		let [map_patch, list_patch, value_patch] =
			["MapPatch", "ListPatch", "Patch"].map(|name| type_arguments(ty, name));
		let is_value_patch = value_patch.is_some();
		let inner = match value_patch.as_deref() {
			Some([inner]) => *inner,
			_ => option_inner(ty).unwrap_or(ty),
		};

		refuse(
			(map_patch.is_some() && !matches!(kind, Kind::Map | Kind::FileMap)).then_some(ty),
			"a `MapPatch` goes with `map` or `map(file)`",
		)?;
		refuse(
			(list_patch.is_some() && !matches!(kind, Kind::List(_))).then_some(ty),
			"a `ListPatch` goes with `list`",
		)?;
		refuse(
			(is_value_patch &&
				!matches!(
					kind,
					Kind::Text |
						Kind::Number |
						Kind::Select |
						Kind::File |
						Kind::Search(_) |
						Kind::Struct
				))
			.then_some(ty),
			"a `Patch` goes with `text`, `number`, `select`, `file`, `search` or `struct`",
		)?;
		let patch = map_patch.or(list_patch).or(value_patch);
		refuse(
			(tui.positional && patch.is_some()).then_some(ty),
			"a patch can't be positional",
		)?;
		if is_value_patch {
			refuse(tui.scope.as_ref(), "a `Patch` can't have a `scope`")?;
			refuse(tui.default.as_ref(), "a `Patch` can't have a `default`")?;
		}

		let spec = Spec {
			ident,
			ty,
			inner,
			docs: field
				.attrs
				.iter()
				.filter(|attr| attr.path().is_ident("doc"))
				.collect(),
			description: description(&field.attrs),
			name,
			long,
			value_name,
			arg,
			flag,
			at,
			ctx,
			patch,
			tui,
		};

		match &spec.tui.kind {
			Kind::Map | Kind::FileMap => Ok(collection::map(&spec)),
			Kind::List(element) => Ok(collection::list(&spec, element)),
			Kind::Group => nested::group(&spec),
			Kind::Struct => nested::structure(&spec),
			_ => scalar::scalar(&spec),
		}
	}

	/// The names of the fields it adds to the args struct
	fn arg_names(&self) -> impl Iterator<Item = &Ident> {
		self.args.iter().filter_map(|arg| arg.ident.as_ref())
	}
}

impl Spec<'_> {
	/// The field the input is given as in the args struct, which is of type
	/// `ty`. `extra` follows what names the input in its `#[arg(…)]`.
	fn arg(&self, extra: TokenStream2, ty: TokenStream2) -> Field {
		let Self {
			ident, docs, arg, ..
		} = self;

		parse_quote! {
			#(#docs)*
			#[arg(#arg #extra)]
			pub #ident: #ty
		}
	}

	/// The field of the input in the inputs struct, which is of type `ty`
	fn field(&self, ty: TokenStream2) -> TokenStream2 {
		let Self { ident, docs, .. } = self;

		quote! {
			#(#docs)*
			pub #ident: #ty,
		}
	}

	/// A flag the input gets beside its own, which is named after it with
	/// `prefix` before: the name of its field in the args struct, the name of
	/// the flag, and how it is written on the command line
	fn beside(&self, prefix: &str) -> (Ident, String, String) {
		let Self { name, long, .. } = self;

		(
			format_ident!("{prefix}_{name}"),
			format!("{prefix}-{long}"),
			format!("--{prefix}-{long}"),
		)
	}

	/// What reports and what asks for a required input that holds a single
	/// value or a list: the statement that adds it to `__missing` when it has
	/// none, and the one that then asks for it with `prompt` and returns that
	/// it did
	fn required(&self, prompt: TokenStream2) -> (TokenStream2, TokenStream2) {
		let Self {
			ident,
			description,
			at,
			..
		} = self;

		(
			quote! {
				if inputs.#ident.get().is_none() {
					__missing.push(crate::error::MissingFlag {
						flag: ::std::string::ToString::to_string(#at),
						description: ::std::string::ToString::to_string(#description),
					});
				}
			},
			quote! {
				if inputs.#ident.get().is_none() {
					#prompt;

					return ::core::result::Result::Ok(true);
				}
			},
		)
	}

	/// Takes the value of the field out of its input, which has to hold one
	/// when it is `required`
	fn finish(&self, required: bool) -> TokenStream2 {
		let Self {
			ident,
			description,
			at,
			..
		} = self;

		if required {
			quote!(__inputs.#ident.require(#at, #description)?)
		} else {
			quote!(__inputs.#ident.into_value())
		}
	}
}

/// The `tui` attribute of a field
fn tui_attr(field: &Field) -> Result<&Attribute, Error> {
	field
		.attrs
		.iter()
		.find(|attr| attr.path().is_ident("tui"))
		.ok_or_else(|| Error::new(field.span(), "expected `#[tui(<kind>)]`"))
}

/// Refuses what was found, with a message at where it is
fn refuse(found: Option<impl Spanned>, message: &str) -> Result<(), Error> {
	match found {
		Some(found) => Err(Error::new(found.span(), message)),
		None => Ok(()),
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

/// The types a type is of, when it is the generic type called `name`: the
/// `T` of an `Option<T>`, a `ListPatch<T>` or a `Patch<T>`, or the `K` and the
/// `V` of a `MapPatch<K, V>`
fn type_arguments<'a>(ty: &'a Type, name: &str) -> Option<Vec<&'a Type>> {
	let Type::Path(type_path) = ty else {
		return None;
	};

	if type_path.qself.is_some() {
		return None;
	}

	let segment = type_path.path.segments.last()?;
	if segment.ident != name {
		return None;
	}

	let PathArguments::AngleBracketed(args) = &segment.arguments else {
		return None;
	};

	Some(
		args.args
			.iter()
			.filter_map(|argument| match argument {
				GenericArgument::Type(ty) => Some(ty),
				_ => None,
			})
			.collect(),
	)
}

/// Whether a type is one of the patch types: `MapPatch`, `ListPatch` or
/// `Patch`
fn is_patch(ty: &Type) -> bool {
	["MapPatch", "ListPatch", "Patch"]
		.iter()
		.any(|name| type_arguments(ty, name).is_some())
}

/// The `T` of an `Option<T>`
fn option_inner(ty: &Type) -> Option<&Type> {
	type_arguments(ty, "Option")?.first().copied()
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
