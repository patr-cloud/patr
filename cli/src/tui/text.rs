use inquire::Text;

use crate::prelude::*;

/// Asks for a line of text
pub fn text(description: &str) -> Result<String, AppError> {
	Ok(Text::new(description).prompt()?)
}
