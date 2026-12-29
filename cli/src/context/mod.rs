use std::fmt::Debug;

use crate::prelude::*;

/// The context of a command that calls the API
mod auth;
/// The context of a command that needs nothing but this machine
mod local;
/// The context of a command that talks to a server
mod server;
/// The context of a command that works on a workspace
mod workspace;

pub use self::{
	auth::{Actor, AuthContext, AuthFlags},
	local::{Confirmation, LocalContext, NoFlags},
	server::ServerContext,
	workspace::{WorkspaceContext, WorkspaceFlags},
};

/// What a command runs with. A command names its context as the `Context` of
/// its `Command` impl, and the context's flags are added to it.
pub trait Context: Sized {
	/// The flags the context adds to a command
	type Flags: clap::Args + Clone + Debug;

	/// Builds the context from its flags. This never writes anything.
	fn build(
		flags: Self::Flags,
		local: LocalContext,
	) -> impl Future<Output = Result<Self, AppError>>;
}
