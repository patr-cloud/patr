#![forbid(unsafe_code)]

//! This crate contains the macros used in this project. It is not intended to
//! be used outside of this project. However, this crate is intended to be a
//! central place for all the macros used in this project, across binaries (CLI,
//! frontend, backend, controller, etc).

use proc_macro::TokenStream;

/// The proc macro for declaring an API endpoint.
mod declare_api_endpoint;
/// The proc macro for declaring a registry endpoint.
mod declare_registry_endpoint;
/// The proc macro for declaring a streaming endpoint. A streaming endpoint is
/// basically a websocket endpoint.
mod declare_stream_endpoint;
/// A macro to generate email templates. This is used to generate the email
/// templates to send in the background worker.
mod email_template;
/// A derive macro for the `HasHeaders` trait.
mod has_headers;
/// A derive macro to generate an enum of all fields and a search struct
/// for a given struct.
mod listable_resource;
/// An attribute macro to register a database migration. Derives the migration
/// name from the source filename and version from the parent directory.
mod migration;
/// A macro to generate the same struct but with all fields optional.
mod optionalize;
/// A proc macro for stripping whitespaces and newlines from SQL queries.
mod query;
/// A macro to generate a recursive enum iterator.
mod recursive_enum_iter;
/// The derive macros of the CLI's commands and their inputs: `Command`,
/// `TuiGroup` and `TuiStruct`.
mod tui;
/// A macro to verify if a given string is a valid regex at compile time.
mod verify_regex;
/// A macro to get the current crate version.
mod version;

/// Declares an API endpoint.
///
/// This macro allows easy definition of an API endpoint along with the request
/// URL, headers, query, body as well as the response headers and body.
/// Generates the required structs for the endpoint. Currently only supports
/// JSON endpoints.
///
/// ## Example usage:
/// ```rust
/// # use headers::AcceptRanges;
/// # use models::prelude::*;
/// // In the root
/// macros::declare_api_endpoint!(
///     /// The documentation for the endpoint.
///     EndpointName,
///     POST "/{workspace_id}/URL/{url_body}" {
///         pub workspace_id: Uuid,
///         pub url_body: String,
///     },
///
///     // Can also use paginated_query = ... for automatic pagination
///     query = {
///         pub param1: u32,
///     },
///     request_headers = {
///         pub header1: AcceptRanges,
///         pub token: BearerToken,
///     },
///     request = {
///         pub body_param1: String,
///     },
///
///     // Ref: AuthenticatorType
///     authentication = {
///         AppAuthentication::<Self>::WorkspaceMembershipAuthenticator {
///             extract_workspace_id: |req| req.path.workspace_id,
///         }
///     },
///     response_headers = {
///         pub header1: AcceptRanges,
///     },
///     response = {
///         pub body_param1: String,
///     },
/// );
/// ```
#[proc_macro]
pub fn declare_api_endpoint(input: TokenStream) -> TokenStream {
	declare_api_endpoint::parse(input)
}

/// Declares a registry endpoint.
///
/// This macro allows easy definition of a registry endpoint along with the
/// request URL, headers, query, body as well as the response headers and body.
/// Generates the required structs for the endpoint. Generates the OCI compliant
/// structs for the endpoint.
///
/// ## Example usage:
/// ```rust
/// # use headers::AcceptRanges;
/// # use models::prelude::*;
/// // In the root
/// macros::declare_registry_endpoint!(
///     /// The documentation for the endpoint.
///     GetManifest,
///     GET "/v2/{workspace_id}/{name}/manifests/{reference}" {
///         pub workspace_id: Uuid,
///         pub name: String,
///         pub reference: String,
///     },
///     request_headers = {
///         pub token: BearerToken,
///     },
///     request = {
///         pub body_param1: String,
///     },
/// );
/// ```
#[proc_macro]
pub fn declare_registry_endpoint(input: TokenStream) -> TokenStream {
	declare_registry_endpoint::parse(input)
}

/// Declares a stream endpoint.
///
/// This macro allows easy definition of a stream endpoint, which is basically a
/// websocket endpoint along with the request URL, headers, query, client
/// message, server message as well as the response headers and body. Generates
/// the required structs for the endpoint.
///
/// ## Example usage:
/// ```rust
/// # use headers::AcceptRanges;
/// # use models::prelude::*;
/// // In the root
/// macros::declare_stream_endpoint!(
///     /// The documentation for the endpoint.
///     EndpointName,
///     GET "/{workspace_id}/URL/{url_body}" {
///         pub workspace_id: Uuid,
///         pub url_body: String,
///     },
///
///     // Can also use paginated_query = ... for automatic pagination
///     query = {
///         pub param1: u32,
///     },
///     request_headers = {
///         pub header1: AcceptRanges,
///         pub token: BearerToken,
///     },
///     client_msg = {
///         Variant1 {
///             body_param1: String,
///         },
///     },
///
///     // Ref: AuthenticatorType
///     authentication = {
///         AppAuthentication::<Self>::WorkspaceMembershipAuthenticator {
///             extract_workspace_id: |req| req.path.workspace_id,
///         }
///     },
///     response_headers = {
///         pub header1: AcceptRanges,
///     },
///     server_msg = {
///         Variant1 {
///             body_param1: String,
///         },
///     },
/// );
/// ```
#[proc_macro]
pub fn declare_stream_endpoint(input: TokenStream) -> TokenStream {
	declare_stream_endpoint::parse(input)
}

/// A derive macro that makes it easy to implement `ListableResource` for a
/// struct. This macro generates an enum of all fields and a search struct for
/// a given struct. The generated enum can be used to filter the results of a
/// paginated request. The generated search struct can be used to filter the
/// results of a paginated request as well.
///
/// ## Example usage:
/// ```rust
/// # use models::prelude::*;
/// #[derive(ListableResource)]
/// pub struct User {
///     pub name: String,
///     pub age: u32,
/// }
/// ```
///
/// This will generate an enum `UserFieldList` with the variants `Name` and
/// `Age`, and a struct `UserSearch` with the fields `name` and `age`. The
/// `UserFieldList` enum can be used to filter the results of a paginated
/// request and the `UserSearch` struct can be used to filter the results of a
/// paginated request as well. The generated enum and struct will also implement
/// the `ListableResource` trait, which can be used to define the fields that
/// can be used to sort the resource in a paginated request.
#[proc_macro_derive(ListableResource, attributes(sortable, search))]
pub fn listable_resource(input: TokenStream) -> TokenStream {
	listable_resource::parse(input)
}

/// A derive macro that turns a struct into a command of the CLI. Each field is
/// an input of the command, and becomes a flag named after it. The field's doc
/// comment is the flag's help.
///
/// The flags of the command's context, the `Context` of its `Command` impl,
/// are added to the command. `#[tui(<kind>, …)]` says what kind of input a
/// field is: `text`, `number`, `secret`, `flag`, `select`, `file`, `search =
/// X`, `map`, `list(<kind>)`, `group` or `struct`, with the modifiers `positional`,
/// `short = 'c'`, `alias = "…"`, `scope = <field>`, `env = "…"`, `default = <expr>`,
/// `validate = <fn>` and `separator = 'c'`. A field is required unless its
/// type is an `Option`, a `bool` or a map.
///
/// An `env` names the environment variable the input is also read from. A
/// `default` is the value the input starts with, which can still be changed. A
/// `flag` with one gets a `--no-` form. A `validate` on a `number` is a
/// function that takes the number and refuses it with an error.
///
/// A `secret` is a line of text that is never shown: not as it is typed, not
/// on the form, and not when the flags are printed. A `select` field is a
/// `ValueEnum`, given as one of its values or picked from them on the form. A
/// `file` field is a `PathBuf`, which the shell is told to complete as a path,
/// and which is completed to the paths that exist as it is typed on the form.
///
/// A `map` field is a `BTreeMap`, whose flag is given once per entry as
/// `KEY=VALUE`, or with the `separator` in place of the `=`. A `map(file)`
/// field is one whose values are `PathBuf`s, which are asked for on the form
/// as a `file` is, after the key.
///
/// A `list(<kind>)` field is a `Vec` of what `<kind>` holds, which is `text`
/// or `search = X`. Its flag is given once per item, or once with the items
/// separated by commas, and so is its `env`. A `Vec` is required, so it
/// needs at least one item, and an `Option<Vec>` is `None` when it was given
/// none. It can't be `positional`, and has no `scope` or `default`. On the
/// form its items are listed under it, where each can be removed and more can
/// be added.
///
/// A `group` field is an enum with `#[derive(TuiGroup)]`, or an `Option` of one.
/// Its flag takes the variant, and every field of the variants is a flag of
/// the command as well. It can't be `positional`, and has no `default`. On the
/// form the inputs of the variant that is picked are listed under it.
///
/// A `struct` field is a struct with `#[derive(TuiStruct)]`, or an `Option` of
/// one. It has no flag of its own: every field of the struct is a flag of the
/// command, with the name of the `struct` field before its own, and `--help`
/// lists them under the field's doc comment. It takes no modifiers. An
/// `Option` of one is `None` when none of its flags was given, and with any of
/// them the required fields of the struct are required inputs of the command.
/// On the form the fields are listed under it.
///
/// A field of a patch type is a change to a value instead of the value, for
/// a command that updates something. The type says so, with no attribute. A
/// `map` or `map(file)` field that is a `MapPatch<K, V>` also gets
/// `--remove-<flag>`, which takes the keys to remove. A `list` field that is
/// a `ListPatch<T>` also gets `--remove-<flag>`, which takes the items to
/// remove as its own flag takes the ones to add. A `text`, `number`,
/// `select`, `file`, `search` or `struct` field that is a `Patch<T>` also gets
/// `--clear-<flag>`, which unsets it. A patch is never
/// required, a key or an item can't be both given and removed, and
/// `--clear-<flag>` can't be given with what it clears. On the form
/// a patch is edited as what it is a patch of, and what is changed there
/// becomes part of it. `prepare` sees a `MapPatchInput`, a `ListPatchInput`
/// or a `PatchInput`, whose `fill` shows the current value below what the
/// flags gave; a map is shown the entries it holds now whose values the
/// form can't show with `fill_current`. A patch type goes with no other kind, can't be
/// `positional`, and can't be in a `TuiGroup` or a `TuiStruct`, and a `Patch`
/// has no `scope` or `default`.
///
/// A `search = X` field holds the ID of an `X`, which implements `Searchable`.
/// It is given by name or ID, or picked from a list on the form. `scope =
/// <field>` names the required field declared before it whose value is the
/// `Scope` of `X`, such as the repository of an image. Inputs are resolved in
/// the order they are declared.
///
/// When a required input wasn't given, or `--interactive` was, the inputs are
/// set on a form with a row per input. `#[command(submit = "…")]` on the
/// struct is the text of the row that submits it, and `#[command(validate =
/// <fn>)]` is a function that takes the finished command and refuses it with
/// an error, which the form shows. With `#[command(form = false)]` the command
/// never opens the form and has no `--interactive`, so a required input that
/// wasn't given is an error.
///
/// ## Example usage:
/// ```rust,ignore
/// /// Create a new workspace
/// #[derive(Command)]
/// pub struct CreateWorkspace {
///     /// The name of the workspace
///     #[tui(text, positional)]
///     pub name: String,
/// }
/// ```
///
/// This will generate a struct `CreateWorkspaceArgs` for clap to parse, with
/// every input optional, and a struct `CreateWorkspaceInputs` that holds them
/// while they are filled in. The `run` of the args builds the context, calls
/// the command's `prepare`, opens the form if it has to, and executes the
/// command.
#[proc_macro_derive(Command, attributes(command, tui))]
pub fn command(input: TokenStream) -> TokenStream {
	tui::command(input)
}

/// A derive macro that turns an enum into a group of inputs of the CLI: a
/// value that is one of several variants, each with its own inputs. A command
/// takes one with a `#[tui(group)]` field.
///
/// The flag of that field takes the variant, written in kebab-case, and the
/// variant's doc comment is what `--help` says of it. Each field of a variant
/// is a flag of the command, named after it without a prefix, with a
/// `#[tui(<kind>, …)]` as on a command. A field that several variants declare
/// is one flag, so it has to have the same type and the same `tui` in each of
/// them. `--help` lists the flags under the enum's doc comment, each with the
/// variants it goes with.
///
/// A field of a variant can't be a `map`, a `list` or a `group`, and can't be
/// `positional` or have a `scope` or an `env`. A `secret` in one is kept out
/// of the `Debug` of the generated args, as it is on a command. Every `search`
/// in a group is looked up with the context of the first one, which the
/// context of the command has to be or deref to.
///
/// A flag that only belongs to other variants than the one that was given is
/// an error. The variant is never worked out from the flags that were given:
/// without it they are kept, and the variant is asked for or missing. The
/// required fields of the variant that is picked are required inputs of the
/// command.
///
/// ## Example usage:
/// ```rust,ignore
/// /// What a managed URL does with a request
/// #[derive(TuiGroup)]
/// pub enum UrlType {
///     /// Send requests to a deployment
///     ProxyDeployment {
///         /// The deployment to send requests to
///         #[tui(search = Deployment)]
///         deployment: Uuid,
///         /// The port of the deployment to send requests to
///         #[tui(number)]
///         port: u16,
///     },
///     /// Redirect requests to another URL
///     Redirect {
///         /// The URL to redirect requests to
///         #[tui(text)]
///         url: String,
///     },
/// }
/// ```
///
/// This will generate an enum `UrlTypeVariant` of the variants without their
/// fields, a struct `UrlTypeArgs` for clap to parse the fields with, and a
/// struct `UrlTypeInputs` that holds the variant that is picked as `variant`
/// and an input per field while they are filled in, which is what a command's
/// `prepare` sees. `UrlTypeInputs::new` builds those from what clap parsed, and
/// the enum's `Group` impl is its row on the form, the prompts of that row and
/// the ones under it, and how the inputs become the enum. The derive of the
/// command names the three by adding to the name of the field's type, so they
/// have to be in scope wherever the enum is.
#[proc_macro_derive(TuiGroup, attributes(tui))]
pub fn tui_group(input: TokenStream) -> TokenStream {
	tui::tui_group(input)
}

/// A derive macro that turns a struct into a struct of inputs of the CLI: a
/// few inputs that are taken together. A command takes one with a
/// `#[tui(struct)]` field, and can take the same struct in several fields.
///
/// Each field of the struct has a `#[tui(<kind>, …)]` as on a command, and is
/// a flag of the command that is named after the command's field and then
/// after it: the `port` of a `startup_probe` is `--startup-probe-port`. The
/// field's doc comment is the flag's help. A `flag` with a `--no-` form gets
/// it before the prefix, as `--no-startup-probe-…`.
///
/// A field can't be a `map`, a `list`, a `group` or a `struct`, and can't be
/// `positional` or have a `short`, an `alias`, a `scope` or an `env`. A
/// `secret` in one is kept out of the `Debug` of the generated args, as it is
/// on a command. Every `search` in a struct is looked up with the context of
/// the first one, which the context of the command has to be or deref to.
///
/// A field is set when it has a value, or when it has a `default` and its flag
/// was given. An optional struct is `None` while none of its fields is set,
/// and once one is, its required fields are required inputs of the command.
///
/// ## Example usage:
/// ```rust,ignore
/// /// How to check that a deployment is up
/// #[derive(TuiStruct)]
/// pub struct Probe {
///     /// The port to check
///     #[tui(number)]
///     pub port: u16,
///     /// The path to request
///     #[tui(text)]
///     pub path: String,
/// }
/// ```
///
/// This will generate a struct `ProbeArgs` of what was given to the flags,
/// with `augment` to add them to a clap command under a prefix and
/// `from_matches` to read them back, and a struct `ProbeInputs` that holds an
/// input per field while they are filled in, which is what a command's
/// `prepare` sees. `ProbeInputs::new` builds those from what clap parsed, and
/// the struct's `TuiStruct` impl is its row on the form, the prompts of that row
/// and the ones under it, and how the inputs become the struct. The derive of
/// the command names the two by adding to the name of the field's type, so
/// they have to be in scope wherever the struct is. For each `struct` field it
/// also generates the `clap::Args` that carries the prefix, named after the
/// field (`StartupProbeFlags`).
#[proc_macro_derive(TuiStruct, attributes(tui))]
pub fn tui_struct(input: TokenStream) -> TokenStream {
	tui::tui_struct(input)
}

/// A derive macro that makes it easy to implement `HasHeader` for every single
/// field in the given struct.
#[proc_macro_derive(HasHeaders)]
pub fn has_headers(input: TokenStream) -> TokenStream {
	has_headers::parse(input)
}

/// A proc macro that strips whitespaces and newlines from SQL queries. Same as
/// `sqlx::query!` but with the added benefit of stripping whitespaces and
/// newlines.
#[proc_macro]
pub fn query(input: TokenStream) -> TokenStream {
	query::parse(input)
}

/// A macro to generate a recursive enum iterator. This macro generates an
/// iterator for a recursive enum. The enum must be a recursive enum, i.e. it
/// must have a variant that contains the enum itself.
///
/// ## Example usage:
/// ```rust
/// # pub enum AnotherEnum {
/// #    Variant1,
/// #    Variant2,
/// # }
/// #
/// // In the root
/// pub enum RecursiveEnum {
///     Variant1,
///     Variant2(AnotherEnum),
/// }
/// ```
///
/// This will generate an iterator for the given recursive enum.
#[proc_macro_derive(RecursiveEnumIter)]
pub fn recursive_enum_iter(input: TokenStream) -> TokenStream {
	recursive_enum_iter::parse(input)
}

/// A macro to get the current crate version. This is used to set the version
/// number for the current database version
#[proc_macro]
pub fn version(input: TokenStream) -> TokenStream {
	version::parse(input)
}

/// Registers a database migration. Place on an async function that takes
/// `(&mut DatabaseConnection, &AppConfig)` and returns `Result<(), ErrorType>`
/// in the api, or `(&mut DatabaseConnection, &RunnerSettings<()>)` returning
/// `Result<(), sqlx::Error>` in the runner. Every migration takes the config,
/// whether or not it uses it.
///
/// The migration name is derived from the source filename and the version
/// from the parent directory name (`v{major}_{minor}_{patch}/`).
///
/// ## Example usage:
/// ```rust
/// #[macros::migration]
/// async fn migrate(
///     connection: &mut DatabaseConnection,
///     _config: &AppConfig,
/// ) -> Result<(), ErrorType> {
///     // migration SQL here
///     Ok(())
/// }
/// ```
#[proc_macro_attribute]
pub fn migration(args: TokenStream, input: TokenStream) -> TokenStream {
	migration::parse(args, input)
}

/// A macro to verify if a given string is a valid regex at compile time.
///
/// ## Example usage:
/// ```rust
/// // In the root
/// macros::verify_regex!(r"^(?:.*[a-z])(?:.*[A-Z])(?:.*\d)(?:.*[@$!%*?&])[A-Za-z\d@$!%*?&]{8,}$");
/// ```
///
/// This will return a compile time error if the given regex is invalid.
#[proc_macro]
pub fn verify_regex(input: TokenStream) -> TokenStream {
	verify_regex::parse(input)
}

/// A macro to generate the same struct but with all fields optional.
/// This is useful for creating a struct that can be used to update an existing
/// struct, where all fields are optional.
/// ## Example usage:
/// ```rust
/// # use ::macros::optionalize;
/// #[optionalize]
/// pub struct User {
///     pub name: String,
///     pub age: u32,
/// }
/// ```
/// This will generate a struct `UserOptional` with all fields optional.
/// The generated struct will have the same fields as the original struct, but
/// all fields will be wrapped in `Option`. The generated struct will also
/// have a few utility methods, such as `any_field_set` to check if any field is
/// set, `all_fields_set` to check if all fields are set, and an implementation
/// of `models::utils::Optionalizable` for the original struct.
/// You can skip individual fields in the generated struct by annotating the
/// original field with `#[optionalize(skip)]`.
/// You can keep an already optional field unchanged with
/// `#[optionalize(keep)]`.
/// Place `#[optionalize]` before other active struct attributes like
/// `#[derive(...)]` to apply them to both original and generated structs.
#[proc_macro_attribute]
pub fn optionalize(args: TokenStream, input: TokenStream) -> TokenStream {
	optionalize::parse(args, input)
}

/// A derive macro that generates an `.into_email_body()` method for email
/// template structs.
///
/// The macro generates two internal Askama wrapper structs (one for `.mjml`,
/// one for `.txt`) with the same fields, plus a subject template. The
/// `.into_email_body()` method renders all three and returns an `EmailBody`
/// containing the subject, HTML (via MJML), and plain text.
///
/// # Example usage:
/// ```rust
/// use macros::EmailTemplate;
///
/// #[derive(EmailTemplate)]
/// #[template(path = "user-sign-up", subject = "Verify your email, {{ username }} | Patr")]
/// pub struct UserSignUpEmail {
///     pub username: String,
///     pub otp: String,
///     pub otp_expiry: String,
/// }
/// ```
#[proc_macro_derive(EmailTemplate, attributes(template))]
pub fn email_template(input: TokenStream) -> TokenStream {
	email_template::parse(input)
}
