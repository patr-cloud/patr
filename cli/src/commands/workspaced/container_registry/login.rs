use std::{
	io::Write as _,
	process::{self, Stdio},
};

use crate::prelude::*;

/// Log the local docker CLI into registry.patr.cloud using your API token
///
/// Username is the literal string `patr` — the server's docker-login handler
/// enforces this.
#[derive(Command)]
#[command(form = false)]
pub struct RegistryLogin {}

impl Command for RegistryLogin {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {} = self;

		let mut child = process::Command::new("docker")
			.args([
				"login",
				"registry.patr.cloud",
				"-u",
				"patr",
				"--password-stdin",
			])
			.stdin(Stdio::piped())
			.stdout(Stdio::null())
			.stderr(Stdio::inherit())
			.spawn()
			.map_err(|e| match e.kind() {
				std::io::ErrorKind::NotFound => AppError::RunnerError(
					"docker not found on PATH. Install Docker first.".to_string(),
				),
				_ => AppError::RunnerError(format!("Failed to run `docker login`: {e}")),
			})?;

		{
			let mut stdin = child.stdin.take().ok_or_else(|| {
				AppError::RunnerError("`docker login` did not expose a stdin handle".to_string())
			})?;
			stdin
				.write_all(ctx.actor.token().0.token().as_bytes())
				.and_then(|()| stdin.write_all(b"\n"))
				.map_err(|e| {
					AppError::RunnerError(format!("Failed to pipe token to docker login: {e}"))
				})?;
			// Dropping the handle here closes the pipe so docker sees EOF on stdin
			// and exits; otherwise `wait()` can hang.
		}

		let status = child
			.wait()
			.map_err(|e| AppError::RunnerError(format!("Failed to wait for docker login: {e}")))?;

		if !status.success() {
			return Err(AppError::RunnerError(format!(
				"`docker login` failed (exit status {status})"
			)));
		}

		Ok(Output {
			text: "Logged in to registry.patr.cloud.".to_string(),
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
