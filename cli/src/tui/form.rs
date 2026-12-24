use crate::prelude::*;

/// A command whose inputs can be asked for. `#[derive(Command)]` implements
/// it.
pub trait Form: Command {
	/// The inputs of the command while they are being filled in, with one
	/// [`Input`] per field
	type Inputs;

	/// The required inputs that have no value yet, in the order they are
	/// declared
	fn missing(inputs: &Self::Inputs) -> Vec<MissingFlag>;

	/// Asks for the first required input that has no value yet, with the
	/// prompt of its kind. It says whether there was one to ask for.
	fn ask(
		inputs: &mut Self::Inputs,
		ctx: &Self::Context,
	) -> impl Future<Output = Result<bool, AppError>>;

	/// Turns the inputs into the command. It fails when a required one has no
	/// value, or when the command's `validate` refuses them.
	fn finish(inputs: Self::Inputs) -> Result<Self, AppError>;
}

/// The inputs of a command while they are being filled in
pub type Inputs<C> = <C as Form>::Inputs;

/// An input of a command while it is being filled in
#[derive(Debug, Clone)]
pub struct Input<T> {
	/// The value, if it has one yet
	value: Option<T>,
	/// What the value is shown as, when that isn't the value itself
	label: Option<String>,
	/// Whether the value was given on the command line
	given: bool,
}

impl<T> Input<T> {
	/// Creates an input from what was given on the command line
	pub fn new(value: Option<T>) -> Self {
		Self {
			given: value.is_some(),
			value,
			label: None,
		}
	}

	/// The value, if it has one yet
	pub fn get(&self) -> Option<&T> {
		self.value.as_ref()
	}

	/// Whether the value was given on the command line
	pub fn is_given(&self) -> bool {
		self.given
	}

	/// Sets the value, unless one was given on the command line
	pub fn fill(&mut self, value: T) {
		if !self.given {
			self.set(value);
		}
	}

	/// Sets the value, over whatever it was
	pub fn set(&mut self, value: T) {
		self.value = Some(value);
		self.label = None;
	}

	/// Sets the value, with what to show it as
	pub fn set_labelled(&mut self, value: T, label: String) {
		self.value = Some(value);
		self.label = Some(label);
	}

	/// Leaves the input without a value
	pub fn clear(&mut self) {
		self.value = None;
		self.label = None;
	}

	/// What the value is shown as: its label, or the value itself
	pub fn shown(&self) -> Option<String>
	where
		T: ToString,
	{
		self.label
			.clone()
			.or_else(|| self.value.as_ref().map(T::to_string))
	}

	/// The value, if it has one
	pub fn into_value(self) -> Option<T> {
		self.value
	}

	/// The value of a required input, which is missing if it has none
	pub fn require(self, flag: &str, description: &str) -> Result<T, AppError> {
		self.value.ok_or_else(|| AppError::MissingInput {
			flags: vec![MissingFlag {
				flag: flag.to_string(),
				description: description.to_string(),
			}],
		})
	}
}

/// Turns the inputs of a command into the command without asking for
/// anything. Required inputs that are missing are an error, which names every
/// one of them.
///
/// `#[derive(Command)]` calls it for a command with `form = false`, in place
/// of [`form`], which calls it when the command can't prompt.
pub fn finish<C>(inputs: C::Inputs) -> Result<C, AppError>
where
	C: Form,
{
	let missing = C::missing(&inputs);

	if !missing.is_empty() {
		return Err(AppError::MissingInput { flags: missing });
	}

	C::finish(inputs)
}

/// Fills in the inputs of a command, and turns them into the command. The
/// required inputs that are missing are asked for one after another, in the
/// order they are declared, and are an error when the command can't prompt.
/// One that is left unanswered ends the command.
pub async fn form<C>(
	mut inputs: C::Inputs,
	ctx: &C::Context,
	local: &LocalContext,
) -> Result<C, AppError>
where
	C: Form,
{
	if !local.interactable() {
		return finish(inputs);
	}

	loop {
		let missing = C::missing(&inputs);

		let Some(asked) = missing.first().map(|missing| missing.flag.clone()) else {
			return C::finish(inputs);
		};

		if !C::ask(&mut inputs, ctx).await? {
			return Err(AppError::MissingInput { flags: missing });
		}

		if C::missing(&inputs)
			.first()
			.is_some_and(|missing| missing.flag == asked)
		{
			return Err(AppError::Aborted);
		}
	}
}
