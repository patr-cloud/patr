use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use inquire::Select;

use crate::prelude::*;

/// A command whose inputs can be filled in on a form. `#[derive(Command)]`
/// implements it.
pub trait Form: Command {
	/// The inputs of the command while they are being filled in, with one
	/// [`Input`] per field
	type Inputs: Clone;

	/// What the form is headed with
	const TITLE: &'static str;
	/// The text of the row that submits the form
	const SUBMIT: &'static str;

	/// The rows of the form, one per input that has one
	fn rows(inputs: &Self::Inputs) -> Vec<Row>;

	/// Opens the prompt of the row at `index`, or of the row at `child` under
	/// it. With `back`, it is opened from the form and can go back to it.
	fn edit(
		inputs: &mut Self::Inputs,
		ctx: &Self::Context,
		index: usize,
		child: Option<usize>,
		back: bool,
	) -> impl Future<Output = Result<(), AppError>>;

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

	/// What the value is shown as on the form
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

/// A row of a form
#[derive(Debug, Clone)]
pub struct Row {
	/// The input's flag as it's written on the command line
	pub flag: String,
	/// What the input is for. A row without one is shown as its value alone.
	pub description: &'static str,
	/// What the input's value is shown as, if it has one
	pub value: Option<String>,
	/// Whether the input has to have a value to submit the form
	pub required: bool,
	/// The input that has to be set before this one can be, if it isn't yet
	pub needs: Option<&'static str>,
	/// The rows nested under this one
	pub children: Vec<Row>,
}

impl Row {
	/// Whether the input is required and has no value
	fn is_missing(&self) -> bool {
		self.required && self.value.is_none()
	}

	/// What the row is shown as
	fn label(&self) -> String {
		let mark = if self.is_missing() { "*" } else { " " };
		let value = self.value.as_deref().unwrap_or("(not set)");

		if self.description.is_empty() {
			format!("{mark} {value}")
		} else {
			format!("{mark} {}: {value}", self.description)
		}
	}
}

/// The rows of a form in the order they are listed, each with the index of
/// its input, and its place under that input's row when it is nested
fn listed(rows: Vec<Row>) -> Vec<(usize, Option<usize>, Row)> {
	rows.into_iter()
		.enumerate()
		.flat_map(|(index, mut row)| {
			let children = std::mem::take(&mut row.children);

			std::iter::once((index, None, row)).chain(
				children
					.into_iter()
					.enumerate()
					.map(move |(child, row)| (index, Some(child), row)),
			)
		})
		.collect()
}

/// The rows of a form that are required and have no value, as [`listed`]
/// lists them
fn missing(rows: Vec<Row>) -> Vec<(usize, Option<usize>, Row)> {
	listed(rows)
		.into_iter()
		.filter(|(_, _, row)| row.is_missing())
		.collect()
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
	let missing = missing(C::rows(&inputs));

	if !missing.is_empty() {
		return Err(AppError::MissingInput {
			flags: missing
				.into_iter()
				.map(|(_, _, row)| MissingFlag {
					flag: row.flag,
					description: row.description.to_string(),
				})
				.collect(),
		});
	}

	C::finish(inputs)
}

/// The terminal's alternate screen, which a form is drawn on so that it leaves
/// nothing behind. Dropping it goes back to the main screen.
struct AlternateScreen;

impl AlternateScreen {
	/// Switches to the alternate screen
	fn enter() -> Self {
		let _ = crossterm::execute!(std::io::stderr(), EnterAlternateScreen);

		Self
	}
}

impl Drop for AlternateScreen {
	fn drop(&mut self) {
		let _ = crossterm::execute!(std::io::stderr(), LeaveAlternateScreen);
	}
}

/// Fills in the inputs of a command, and turns them into the command. The
/// required inputs that are missing are asked for one after another, in the
/// order they are declared, and are an error when the command can't prompt.
/// The form, which lists every input, only opens with `--interactive`.
pub async fn form<C>(
	mut inputs: C::Inputs,
	ctx: &C::Context,
	local: &LocalContext,
) -> Result<C, AppError>
where
	C: Form,
{
	if !local.interactive {
		if !local.interactable() {
			return finish(inputs);
		}

		loop {
			let missing = missing(C::rows(&inputs));

			let Some(&(index, child, _)) = missing.first() else {
				return C::finish(inputs);
			};

			C::edit(&mut inputs, ctx, index, child, false).await?;

			if self::missing(C::rows(&inputs))
				.iter()
				.any(|(at, under, _)| (*at, *under) == (index, child))
			{
				return Err(AppError::Aborted);
			}
		}
	}

	let _screen = AlternateScreen::enter();

	let mut cursor = 0;
	let mut help = None::<String>;

	loop {
		let rows = listed(C::rows(&inputs));
		let missing = rows.iter().filter(|(_, _, row)| row.is_missing()).count();

		let mut options = rows
			.iter()
			.map(|(_, child, row)| match child {
				Some(_) => format!("    {}", row.label()),
				None => row.label(),
			})
			.collect::<Vec<_>>();
		options.push(match missing {
			0 => C::SUBMIT.to_string(),
			1 => format!("{} (1 required input missing)", C::SUBMIT),
			missing => format!("{} ({missing} required inputs missing)", C::SUBMIT),
		});

		clear_screen();

		let mut select = Select::new(C::TITLE, options)
			.without_filtering()
			.with_starting_cursor(cursor)
			.with_page_size(
				crossterm::terminal::size()
					.map_or(0, |(_, height)| usize::from(height).saturating_sub(2))
					.max(Select::<String>::DEFAULT_PAGE_SIZE),
			);
		if let Some(help) = &help {
			select = select.with_help_message(help);
		}

		cursor = select.raw_prompt()?.index;
		help = None;

		let Some((index, child, row)) = rows.get(cursor) else {
			if missing == 0 {
				match C::finish(inputs.clone()) {
					Err(AppError::InvalidInput(message)) => help = Some(message),
					command => return command,
				}
			}

			continue;
		};

		if let Some(needs) = row.needs {
			help = Some(format!("Set the {needs} first"));
			continue;
		}

		match C::edit(&mut inputs, ctx, *index, *child, true).await {
			Err(AppError::InvalidInput(message)) => help = Some(message),
			edited => edited?,
		}
	}
}
