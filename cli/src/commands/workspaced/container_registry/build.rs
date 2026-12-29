use std::{
	collections::BTreeMap,
	path::PathBuf,
	process::{self, Stdio},
};

use models::api::workspace::container_registry::*;
use serde::Serialize;

use super::login::RegistryLogin;
use crate::prelude::*;

/// Build a Dockerfile and (optionally) push it to the Patr registry
#[derive(Command)]
pub struct BuildImage {
	/// Docker build context (defaults to the current directory)
	#[tui(file, positional, default = PathBuf::from("."))]
	pub context: PathBuf,
	/// Path to the Dockerfile. Forwarded to `docker build -f`. Leave unset
	/// to let docker use `<context>/Dockerfile`.
	#[tui(file, short = 'f')]
	pub file: Option<PathBuf>,
	/// The repository to build the image for
	#[tui(search = ContainerRepository, short = 'r', alias = "repo")]
	pub repository: Uuid,
	/// Destination tag. Defaults to interactive prompt for `latest`.
	#[tui(text, short = 't')]
	pub tag: Option<String>,
	/// Push after a successful build without prompting. Without this flag,
	/// you're asked in a terminal; in non-TTY the image is built and left
	/// locally.
	#[tui(flag)]
	pub push: bool,
	/// Forwarded to `docker build --platform`
	#[tui(text)]
	pub platform: Option<String>,
	/// Forwarded to `docker build --build-arg`
	///
	/// Given once per argument as `KEY=VALUE`.
	#[tui(map)]
	pub build_arg: BTreeMap<String, String>,
}

/// The JSON output of [`BuildImage`]
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildImageOutput {
	/// The image as it was built, with its registry and its tag
	pub image: String,
	/// Whether the image was pushed to the registry
	pub pushed: bool,
}

impl Command for BuildImage {
	type Context = WorkspaceContext;
	type Output = Output<BuildImageOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			context,
			file,
			repository: repository_id,
			tag,
			push,
			platform,
			build_arg,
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

		let tag = if let Some(tag) = tag {
			tag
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

		let mut cmd = process::Command::new("docker");
		cmd.arg("build").args(["-t", &target]);
		if let Some(file) = &file {
			cmd.arg("-f").arg(file);
		}
		if let Some(platform) = &platform {
			cmd.args(["--platform", platform]);
		}
		for (key, value) in &build_arg {
			cmd.args(["--build-arg", &format!("{key}={value}")]);
		}
		cmd.arg(&context);
		cmd.stdout(Stdio::inherit()).stderr(Stdio::inherit());

		let status = cmd.status().map_err(|e| match e.kind() {
			std::io::ErrorKind::NotFound => AppError::RunnerError(
				"docker not found on PATH. Make sure docker is installed.".to_string(),
			),
			_ => AppError::RunnerError(format!("Failed to run `docker build`: {e}")),
		})?;
		if !status.success() {
			return Err(AppError::RunnerError(format!(
				"`docker build` failed (exit status {status})"
			)));
		}

		let should_push = if push {
			true
		} else if ctx.interactable() {
			ctx.ask("Do you want to push this image to the registry?", true)?
		} else {
			eprintln!(
				"Built `{target}` locally. Re-run with `--push` (or in a terminal) to publish it."
			);
			false
		};

		if !should_push {
			return Ok(Output {
				text: format!("Built {target} (not pushed)"),
				json: BuildImageOutput {
					image: target,
					pushed: false,
				},
			});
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
			json: BuildImageOutput {
				image: target,
				pushed: true,
			},
		})
	}
}
