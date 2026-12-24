use crate::prelude::*;

/// Rename the workspace
#[derive(Command)]
pub struct RenameWorkspace {
	/// New name of the workspace
	#[tui(text, short = 'n')]
	pub name: String,
}

impl Command for RenameWorkspace {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, _ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self { name: _name } = self;

		todo!()
	}
}
