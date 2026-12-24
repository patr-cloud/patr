use syn::{
	Error,
	Expr,
	ExprLit,
	ExprPath,
	Ident,
	Lit,
	Meta,
	MetaNameValue,
	Token,
	parse::{Parse, ParseStream},
	punctuated::Punctuated,
	spanned::Spanned,
};

use super::{Element, Kind, Tui, refuse};

impl Parse for Tui {
	fn parse(input: ParseStream) -> Result<Self, Error> {
		let span = input.span();

		let mut kind = None;
		let mut positional = None;
		let mut short = None;
		let mut aliases = Vec::new();
		let mut scope = None;
		let mut env = None;
		let mut default = None;
		let mut validate = None;
		let mut separator = None;

		let metas = Punctuated::<Meta, Token![,]>::parse_terminated_with(input, |input| {
			if input.peek(Token![struct]) {
				return input
					.parse::<Token![struct]>()
					.map(|token| Meta::Path(Ident::new("struct", token.span).into()));
			}

			input.parse::<Meta>()
		})?;

		for meta in metas {
			let unknown = Error::new(meta.span(), "unknown `tui` kind or modifier");

			match meta {
				Meta::Path(path) if path.is_ident("positional") => {
					positional = Some(path.span());
				}
				Meta::Path(path) => {
					let simple = match path.get_ident().map(Ident::to_string).as_deref() {
						Some("text") => Kind::Text,
						Some("number") => Kind::Number,
						Some("secret") => Kind::Secret,
						Some("flag") => Kind::Flag,
						Some("select") => Kind::Select,
						Some("file") => Kind::File,
						Some("map") => Kind::Map,
						Some("group") => Kind::Group,
						Some("struct") => Kind::Struct,
						_ => return Err(unknown),
					};

					refuse(kind.is_some().then_some(&path), "expected a single kind")?;
					kind = Some(simple);
				}
				Meta::List(list) if list.path.is_ident("list") => {
					refuse(
						kind.is_some().then_some(&list.path),
						"expected a single kind",
					)?;

					kind = Some(Kind::List(match list.parse_args::<Meta>()? {
						Meta::Path(element) if element.is_ident("text") => Element::Text,
						Meta::NameValue(MetaNameValue {
							path: element,
							value:
								Expr::Path(ExprPath {
									qself: None,
									path: target,
									..
								}),
							..
						}) if element.is_ident("search") => Element::Search(target),
						element => {
							return Err(Error::new(
								element.span(),
								"`list` supports `text` and `search` elements",
							));
						}
					}));
				}
				Meta::List(list) if list.path.is_ident("map") => {
					refuse(
						kind.is_some().then_some(&list.path),
						"expected a single kind",
					)?;

					kind = Some(match list.parse_args::<Meta>()? {
						Meta::Path(value) if value.is_ident("file") => Kind::FileMap,
						value => {
							return Err(Error::new(value.span(), "`map` supports `file` values"));
						}
					});
				}
				Meta::NameValue(MetaNameValue { path, value, .. }) => {
					match (path.get_ident().map(Ident::to_string).as_deref(), value) {
						(
							Some("search"),
							Expr::Path(ExprPath {
								qself: None,
								path: target,
								..
							}),
						) => {
							refuse(kind.is_some().then_some(&path), "expected a single kind")?;
							kind = Some(Kind::Search(target));
						}
						(
							Some("scope"),
							Expr::Path(ExprPath {
								qself: None,
								path: field,
								..
							}),
						) => {
							let Some(field) = field.get_ident() else {
								return Err(Error::new(
									field.span(),
									"expected the name of a field",
								));
							};

							scope = Some(field.clone());
						}
						(
							Some("validate"),
							Expr::Path(ExprPath {
								qself: None,
								path: function,
								..
							}),
						) => validate = Some(function),
						(
							Some("short"),
							Expr::Lit(ExprLit {
								lit: Lit::Char(value),
								..
							}),
						) => short = Some(value),
						(
							Some("separator"),
							Expr::Lit(ExprLit {
								lit: Lit::Char(value),
								..
							}),
						) => separator = Some(value),
						(
							Some("alias"),
							Expr::Lit(ExprLit {
								lit: Lit::Str(value),
								..
							}),
						) => aliases.push(value),
						(
							Some("env"),
							Expr::Lit(ExprLit {
								lit: Lit::Str(value),
								..
							}),
						) => env = Some(value),
						(Some("default"), value) => default = Some(value),
						_ => return Err(unknown),
					}
				}
				_ => return Err(unknown),
			}
		}

		let Some(kind) = kind else {
			return Err(Error::new(
				span,
				"expected a kind: `text`, `number`, `secret`, `flag`, `select`, `file`, `search = \
				 <type>`, `map`, `list(<kind>)`, `group` or `struct`",
			));
		};

		if let Kind::List(_) = kind {
			refuse(positional, "a `list` can't be positional")?;
			refuse(scope.as_ref(), "a `list` can't have a `scope`")?;
			refuse(default.as_ref(), "a `list` can't have a `default`")?;
		}

		if let Kind::Group = kind {
			refuse(positional, "a `group` can't be positional")?;
			refuse(default.as_ref(), "a `group` can't have a `default`")?;
		}

		if let Kind::Struct = kind {
			refuse(positional, "a `struct` can't be positional")?;
			refuse(default.as_ref(), "a `struct` can't have a `default`")?;
			refuse(
				short.as_ref(),
				"a `struct` has no flag of its own to give a `short` to",
			)?;
			refuse(
				aliases.first(),
				"a `struct` has no flag of its own to give an `alias` to",
			)?;
			refuse(
				env.as_ref(),
				"a `struct` has no flag of its own to read an `env` from",
			)?;
		}

		refuse(
			scope.as_ref().filter(|_| !matches!(kind, Kind::Search(_))),
			"only a `search` can have a `scope`",
		)?;
		refuse(
			validate.as_ref().filter(|_| !matches!(kind, Kind::Number)),
			"only a `number` can have a `validate`",
		)?;
		refuse(
			separator
				.as_ref()
				.filter(|_| !matches!(kind, Kind::Map | Kind::FileMap)),
			"only a `map` can have a `separator`",
		)?;

		if let Some(span) = positional {
			refuse(
				matches!(kind, Kind::Flag).then_some(span),
				"a `flag` can't be positional",
			)?;
			refuse(
				(short.is_some() || !aliases.is_empty()).then_some(span),
				"a positional has no flag to give a `short` or an `alias` to",
			)?;
			refuse(
				env.is_some().then_some(span),
				"a positional can't have an `env`",
			)?;
		}

		Ok(Self {
			kind,
			positional: positional.is_some(),
			short,
			aliases,
			scope,
			env,
			default,
			validate,
			separator,
		})
	}
}
