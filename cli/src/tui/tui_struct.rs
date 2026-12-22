use super::Row;
use crate::prelude::*;

/// A value that is a few inputs taken together, such as the port and the path
/// of a probe. `#[derive(TuiStruct)]` implements it for a struct, and a
/// command takes one with a `#[tui(struct)]` field, whose name every flag of
/// the struct is prefixed with.
pub trait TuiStruct: Sized {
	/// The context its inputs are looked up with
	type Context;
	/// The inputs of its fields, while they are being filled in
	type Inputs: Clone;

	/// The row of the struct on the form: what its fields are set to, with a
	/// row per field nested under it. `flag` is what its flags start with. A
	/// required field is missing when the struct is `required`, and also when
	/// it isn't but another field of it is set, since a struct is given whole
	/// or not at all.
	fn row(
		inputs: &Self::Inputs,
		flag: &'static str,
		description: &'static str,
		required: bool,
	) -> Row;

	/// Opens the prompt of the row at `child` under the struct's own, and says
	/// whether it was answered. The struct's own row asks for each field in
	/// turn, or asks whether to remove the struct when it is set and isn't
	/// `required`. With `back`, it is opened from the form and can go back to
	/// it.
	fn edit(
		inputs: &mut Self::Inputs,
		ctx: &Self::Context,
		description: &str,
		required: bool,
		child: Option<usize>,
		back: bool,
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
