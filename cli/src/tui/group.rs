use clap::ValueEnum;

use crate::prelude::*;

/// A value that is one of several variants, each with its own inputs, such as
/// what a managed URL does with a request. `#[derive(TuiGroup)]` implements it
/// for an enum, and a command takes one with a `#[tui(group)]` field.
pub trait Group: Sized {
	/// The context its inputs are looked up with
	type Context;
	/// The variant that is picked and the inputs of every variant, while they
	/// are being filled in
	type Inputs;

	/// The required inputs of the group that have no value yet. The variant
	/// is one, as `flag`, when the group is `required`, and also when it isn't
	/// but an input of a variant was given on the command line, since the
	/// variant is never worked out from those. Once a variant is picked, they
	/// are the required inputs of that variant.
	fn missing(
		inputs: &Self::Inputs,
		flag: &str,
		description: &str,
		required: bool,
	) -> Vec<MissingFlag>;

	/// Asks for the first of those: which variant, with `description`, or an
	/// input of the one that is picked. It says whether there was one to ask
	/// for.
	fn ask(
		inputs: &mut Self::Inputs,
		ctx: &Self::Context,
		description: &str,
		required: bool,
	) -> impl Future<Output = Result<bool, AppError>>;

	/// Turns the inputs into the variant that is picked, or nothing when none
	/// is. It fails when a required input of that variant has no value, and
	/// when an input of a variant was given on the command line without the
	/// variant, which is then missing as `flag`.
	fn finish(
		inputs: Self::Inputs,
		flag: &str,
		description: &str,
	) -> Result<Option<Self>, AppError>;
}

/// The error for a flag that was given without belonging to the variant that
/// was, such as `--port` with `--type redirect`. `group` is the flag the
/// variant is given with.
///
/// `#[derive(TuiGroup)]` calls it when the command starts, before anything is
/// looked up.
pub fn misplaced_flag<V>(flag: &str, group: &str, variant: &V) -> AppError
where
	V: ValueEnum,
{
	AppError::InvalidInput(format!(
		"`{flag}` can't be given with `{group} {}`",
		variant
			.to_possible_value()
			.map(|choice| choice.get_name().to_string())
			.unwrap_or_default()
	))
}
