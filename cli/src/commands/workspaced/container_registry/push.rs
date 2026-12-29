use std::{
	path::PathBuf,
	process::{self, Stdio},
};

use models::api::workspace::container_registry::*;
use serde::Serialize;

use super::login::RegistryLogin;
use crate::prelude::*;

/// Tag a local image with the Patr registry URL and push it
#[derive(Command)]
pub struct PushImage {
	/// A local image reference (e.g. `my-app:latest` or a digest)
	#[tui(text, positional)]
	pub source: String,
	/// The repository to push the image to
	#[tui(search = ContainerRepository, short = 'r', alias = "repo")]
	pub repository: Uuid,
	/// Destination tag. Defaults to the tag in `source`, else prompts.
	#[tui(text, short = 't')]
	pub tag: Option<String>,
}

/// The JSON output of [`PushImage`]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PushImageOutput {
	/// The image as it was pushed, with its registry and its tag
	pub image: String,
}

impl Command for PushImage {
	type Context = WorkspaceContext;
	type Output = Output<PushImageOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			source,
			repository: repository_id,
			tag,
		} = self;

		let repository = make_request(
			&ctx.instance,
			ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
				.path(GetContainerRepositoryInfoPath {
					workspace_id: ctx.workspace_id,
					repository_id,
				})
				.headers(GetContainerRepositoryInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.repository;

		// Digest refs (`image@sha256:…`) look like they have a tag after the last
		// `:`, but that `:` belongs to the digest — don't infer a tag from it.
		let inferred_tag = (!source.contains('@'))
			.then(|| source.rsplit_once(':'))
			.flatten()
			.and_then(|(_, rest)| {
				(!rest.is_empty() && !rest.contains('/')).then(|| rest.to_string())
			});

		let tag = if let Some(tag) = tag {
			tag
		} else if let Some(inferred) = inferred_tag {
			inferred
		} else if ctx.interactable() {
			if !ctx.ask("No tag specified. Use 'latest'?", true)? {
				return Err(AppError::RunnerError(
					"No tag specified. Re-run with `-t <tag>`.".to_string(),
				));
			}
			"latest".to_string()
		} else {
			return Err(AppError::RunnerError(
				"No tag specified and not running in a terminal. Pass `-t <tag>` explicitly."
					.to_string(),
			));
		};

		let registry = ctx.instance.registry();
		let target = format!(
			"{registry}/{}/{}:{}",
			ctx.workspace_id, repository.name, tag
		);

		let status = process::Command::new("docker")
			.args(["tag", &source, &target])
			.stdout(Stdio::inherit())
			.stderr(Stdio::inherit())
			.status()
			.map_err(|e| match e.kind() {
				std::io::ErrorKind::NotFound => AppError::RunnerError(
					"docker not found on PATH. Install Docker first.".to_string(),
				),
				_ => AppError::RunnerError(format!("Failed to run `docker tag`: {e}")),
			})?;
		if !status.success() {
			return Err(AppError::RunnerError(format!(
				"`docker tag {source} {target}` failed (exit status {status}). Is the source \
				 image present locally?"
			)));
		}

		let docker_logged_in = std::env::var_os("DOCKER_CONFIG")
			.filter(|dir| !dir.is_empty())
			.map(PathBuf::from)
			.or_else(|| dirs::home_dir().map(|home| home.join(".docker")))
			.map(|dir| dir.join("config.json"))
			.and_then(|path| std::fs::read_to_string(path).ok())
			.and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
			.and_then(|v| v.get("auths").and_then(|a| a.get(&registry)).cloned())
			.is_some();

		if !docker_logged_in {
			let should_login = ctx.interactable() &&
				ctx.ask(&format!("Not logged in to {registry}. Log in now?"), true)?;

			if !should_login {
				return Err(AppError::RunnerError(format!(
					"Not logged in to {registry}. Run `patr registry login` first."
				)));
			}

			RegistryLogin {}.execute(ctx).await?;
		}

		let status = process::Command::new("docker")
			.args(["push", &target])
			.stdout(Stdio::inherit())
			.stderr(Stdio::inherit())
			.status()
			.map_err(|e| AppError::RunnerError(format!("Failed to run `docker push`: {e}")))?;
		if !status.success() {
			return Err(AppError::RunnerError(format!(
				"`docker push {target}` failed (exit status {status}). If this is an auth error, \
				 try `patr registry login` first."
			)));
		}

		Ok(Output {
			text: format!("Pushed {target}"),
			json: PushImageOutput { image: target },
		})
	}
}
