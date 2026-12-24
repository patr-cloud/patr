use crate::prelude::*;

/// A value that is a few inputs taken together, such as the port and the path
/// of a probe. `#[derive(TuiStruct)]` implements it for a struct, and a
/// command takes one with a `#[tui(struct)]` field, whose name every flag of
/// the struct is prefixed with.
pub trait TuiStruct: Sized {
	/// The context its inputs are looked up with
	type Context;
	/// The inputs of its fields, while they are being filled in
	type Inputs;

	/// The required fields of the struct that have no value yet, each as
	/// `flag` followed by its name. There are none unless the struct is
	/// `required` or another field of it is set, since a struct is given
	/// whole or not at all.
	fn missing(inputs: &Self::Inputs, flag: &str, required: bool) -> Vec<MissingFlag>;

	/// Asks for the first of those, and says whether there was one to ask for
	fn ask(
		inputs: &mut Self::Inputs,
		ctx: &Self::Context,
		required: bool,
	) -> impl Future<Output = Result<bool, AppError>>;

	/// Turns the inputs into the struct, or nothing when it isn't `required`
	/// and none of its fields is set. It fails when a required field has no
	/// value, which is then missing as `flag` followed by its name.
	fn finish(
		inputs: Self::Inputs,
		flag: &str,
		description: &str,
		required: bool,
	) -> Result<Option<Self>, AppError>;
}
