use std::path::Path;

use clap::Subcommand;
use models::api::workspace::{
	deployment::{deploy_history::*, *},
	secret::Secret,
};

use self::history::HistoryCommand;
pub use self::{
	config_mount::DeploymentConfigMountArgs,
	create::CreateDeploymentArgs,
	delete::DeleteDeploymentArgs,
	info::DeploymentInfoArgs,
	list::ListDeploymentsArgs,
	logs::DeploymentLogsArgs,
	revert::RevertDeploymentArgs,
	start::StartDeploymentArgs,
	stop::StopDeploymentArgs,
	update::UpdateDeploymentArgs,
	wait::WaitForDeploymentArgs,
};
use crate::{prelude::*, tui::Input};

/// Print what a config mount of a deployment holds
mod config_mount;
/// Create a new deployment
mod create;
/// Delete a deployment
mod delete;
/// The images a deployment ran before
mod history;
/// Print info about a deployment
mod info;
/// List all deployments in the workspace
mod list;
/// Print the logs of a deployment
mod logs;
/// Revert a deployment to an image it ran before
mod revert;
/// Start a deployment
mod start;
/// Stop a deployment
mod stop;
/// Change a deployment
mod update;
/// Wait for a deployment to be in a status
mod wait;

/// The largest file a config mount can hold, which is the largest the
/// dashboard takes
const MAX_CONFIG_MOUNT_SIZE: usize = 1024 * 1024;

/// The fewest characters of an image's digest that point at it in a
/// deployment's history
const MIN_DIGEST_LENGTH: usize = 7;

/// The longest path a volume can be mounted at
const MAX_VOLUME_PATH_LENGTH: usize = 4096;

/// All infrastructure related commands (e.g. deployments, databases, etc.)
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum DeploymentCommand {
	/// The commands that can be executed on deployments
	#[command(subcommand, name = "deployment")]
	DeploymentAction(DeploymentActionCommand),
	/// The command to list all deployments in the workspace
	#[command(name = "deployments")]
	ListDeployments(ListDeploymentsArgs),
}

/// The actions that can be performed on a deployment
#[derive(Debug, Clone, Subcommand)]
#[command(rename_all = "kebab-case")]
pub enum DeploymentActionCommand {
	/// The command to list all deployments in the workspace
	#[command(name = "list")]
	List(ListDeploymentsArgs),
	/// The command to print info about a deployment
	#[command(name = "info", alias = "get", alias = "show")]
	Info(DeploymentInfoArgs),
	/// The command to create a new deployment
	#[command(name = "new", alias = "create", alias = "add", alias = "init")]
	Create(CreateDeploymentArgs),
	/// The command to change a deployment
	#[command(name = "update", alias = "edit")]
	Update(UpdateDeploymentArgs),
	/// The command to start a deployment
	#[command(name = "start", alias = "run", alias = "up")]
	Start(StartDeploymentArgs),
	/// The command to stop a deployment
	#[command(name = "stop", alias = "down")]
	Stop(StopDeploymentArgs),
	/// The command to print the logs of a deployment
	#[command(name = "logs", alias = "log")]
	Logs(DeploymentLogsArgs),
	/// The commands that can be executed on the images a deployment ran before
	#[command(subcommand, name = "history", alias = "deploy-history")]
	History(HistoryCommand),
	/// The command to revert a deployment to an image it ran before
	#[command(name = "revert", alias = "rollback")]
	Revert(RevertDeploymentArgs),
	/// The command to wait for a deployment to be in a status
	#[command(name = "wait")]
	Wait(WaitForDeploymentArgs),
	/// The command to print what a config mount of a deployment holds
	#[command(name = "config-mount", alias = "mount")]
	ConfigMount(DeploymentConfigMountArgs),
	/// The command to delete a deployment
	#[command(name = "delete", alias = "remove", alias = "rm")]
	Delete(DeleteDeploymentArgs),
}

/// Dispatch a deployment subcommand to its handler.
pub async fn execute(
	command: DeploymentCommand,
	global_args: GlobalArgs,
	state: AppState,
) -> Result<Output<serde_json::Value>, AppError> {
	use DeploymentActionCommand::*;

	match command {
		DeploymentCommand::DeploymentAction(List(args)) |
		DeploymentCommand::ListDeployments(args) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Info(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Create(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Update(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Start(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Stop(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Logs(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(History(command)) => {
			history::execute(command, global_args, state).await
		}
		DeploymentCommand::DeploymentAction(Revert(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(Wait(args)) => args.run(global_args, state).await,
		DeploymentCommand::DeploymentAction(ConfigMount(args)) => {
			args.run(global_args, state).await
		}
		DeploymentCommand::DeploymentAction(Delete(args)) => args.run(global_args, state).await,
	}
}

/// Reads the variables out of a dotenv file, which holds a `KEY=VALUE` on
/// each line. Blank lines and lines that start with `#` are skipped, and so
/// is an `export` before the key. A value can be in single or double quotes,
/// which are taken off it, and a `#` after the value starts a comment: after
/// the closing quote of a quoted value, or after a space in one that isn't
/// quoted. Nothing in a value is escaped or substituted.
///
/// A line that isn't one of those is refused by its number alone, since what
/// it holds may be a secret.
fn parse_env_file(contents: &str, path: &Path) -> Result<Vec<(String, String)>, AppError> {
	let mut variables = vec![];

	for (index, line) in contents.lines().enumerate() {
		let refused = || {
			AppError::InvalidInput(format!(
				"line {} of `{}` isn't a `KEY=VALUE`",
				index + 1,
				path.display()
			))
		};

		let line = line.trim();

		if line.is_empty() || line.starts_with('#') {
			continue;
		}

		let line = line
			.strip_prefix("export ")
			.map_or(line, |variable| variable.trim_start());
		let (key, value) = line.split_once('=').ok_or_else(refused)?;
		let key = key.trim_end();
		let value = value.trim_start();

		if key.is_empty() || key.contains(char::is_whitespace) {
			return Err(refused());
		}

		let value = match value.chars().next() {
			Some(quote @ ('"' | '\'')) => {
				let (value, rest) = value[1..].split_once(quote).ok_or_else(refused)?;
				let rest = rest.trim_start();

				if !rest.is_empty() && !rest.starts_with('#') {
					return Err(refused());
				}

				value
			}
			Some('#') => "",
			_ => value
				.find(" #")
				.or_else(|| value.find("\t#"))
				.map_or(value, |comment| &value[..comment])
				.trim_end(),
		};

		variables.push((key.to_string(), value.to_string()));
	}

	Ok(variables)
}

/// Reads the variables that a dotenv file holds, as [`parse_env_file`] parses
/// them
fn read_env_file(path: &Path) -> Result<Vec<(String, String)>, AppError> {
	let contents = std::fs::read_to_string(path).map_err(|error| {
		AppError::InvalidInput(format!("`{}` can't be read: {error}", path.display()))
	})?;

	parse_env_file(&contents, path)
}

/// Refuses a scale of no instances
fn at_least_one(scale: &u16) -> Result<(), AppError> {
	if *scale < 1 {
		return Err(AppError::InvalidInput(
			"a deployment runs at least 1 instance".to_string(),
		));
	}

	Ok(())
}

/// Refuses a volume at a path that can't hold one
fn check_volume_path(path: &str) -> Result<(), AppError> {
	if path.len() > MAX_VOLUME_PATH_LENGTH ||
		!path.starts_with('/') ||
		path.split('/')
			.skip(1)
			.any(|segment| ["", ".", ".."].contains(&segment))
	{
		return Err(AppError::InvalidInput(format!(
			"`{path}` isn't an absolute path without a trailing `/`, `.` or `..`"
		))
		.for_flag("--volume"));
	}

	Ok(())
}

/// Reads the file a config mount is given as, and refuses one that is too
/// large to be one
fn read_config_mount(file: &Path) -> Result<Base64String, AppError> {
	let contents = std::fs::read(file).map_err(|error| {
		AppError::InvalidInput(format!("`{}` can't be read: {error}", file.display()))
			.for_flag("--config-mount")
	})?;

	if contents.len() > MAX_CONFIG_MOUNT_SIZE {
		return Err(
			AppError::InvalidInput(format!("`{}` is larger than 1 MB", file.display()))
				.for_flag("--config-mount"),
		);
	}

	Ok(Base64String::from(contents))
}

/// Refuses a `--timeout` or a `--no-timeout` without the `--wait` it is for,
/// and the two together
fn check_wait(
	wait: &Input<bool>,
	timeout: &Input<u64>,
	no_timeout: &Input<bool>,
) -> Result<(), AppError> {
	check_timeout(timeout, no_timeout)?;

	if wait.get() != Some(&true) {
		if timeout.is_given() {
			return Err(AppError::InvalidInput("it needs --wait".to_string()).for_flag("--timeout"));
		}

		if no_timeout.get() == Some(&true) {
			return Err(
				AppError::InvalidInput("it needs --wait".to_string()).for_flag("--no-timeout")
			);
		}
	}

	Ok(())
}

/// Waits for a deployment to be in any one of the `targets` statuses, as
/// [`wait_for`] waits, and hands it back as it was last read
async fn wait_for_status(
	ctx: &WorkspaceContext,
	deployment_id: Uuid,
	targets: &[DeploymentStatus],
	timeout: Option<u64>,
) -> Result<GetDeploymentInfoResponse, AppError> {
	let shown = |status: DeploymentStatus| status.to_string().replace('_', " ");

	let targets = targets.iter().copied().map(shown).collect::<Vec<_>>();

	wait_for(ctx, &targets, timeout, async || {
		let response = make_request(
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;
		let name = response.deployment.name.clone();
		let status = shown(response.deployment.status);

		Ok((response, name, status))
	})
	.await
}

/// The start of an image digest that it is shown as, without its algorithm
fn short_digest(digest: &str) -> &str {
	let hash = digest.split_once(':').map_or(digest, |(_, hash)| hash);

	hash.get(..12).unwrap_or(hash)
}

/// Lists every image a deployment ran before, newest first
async fn list_deploy_history(
	ctx: &WorkspaceContext,
	deployment_id: Uuid,
) -> Result<Vec<DeploymentDeployHistory>, AppError> {
	let mut deploys = vec![];
	let mut start = 0;

	loop {
		let response = make_request(
			ApiRequest::<ListDeploymentDeployHistoryRequest>::builder()
				.path(ListDeploymentDeployHistoryPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.headers(ListDeploymentDeployHistoryRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					page: start / ListResourceQuery::DEFAULT_PAGE_SIZE,
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					search: Default::default(),
					sort: Default::default(),
					additional_query: (),
				})
				.build(),
		)
		.await?;

		start += response.body.deploys.len();
		deploys.extend(response.body.deploys);

		if start >= response.headers.total_count.0 {
			break;
		}
	}

	Ok(deploys)
}

/// Finds the secret that `--env-secret` sets the variable `key` from, by its
/// name or its ID. One that isn't found is named by the variable and not by
/// what was given, which may be a value that was meant for `--env`.
async fn resolve_env_secret(
	ctx: &WorkspaceContext,
	key: &str,
	secret: &str,
) -> Result<Uuid, AppError> {
	crate::tui::resolve::<Secret>(ctx, &(), secret)
		.await
		.map_err(|error| {
			match error {
				AppError::NotFound { .. } => AppError::InvalidInput(format!(
					"`{key}` isn't given the name or the ID of a secret in the workspace"
				)),
				error => error,
			}
			.for_flag("--env-secret")
		})
}

/// Finds the image in a deployment's history that `given` points at: its
/// whole digest, or the start of it, with or without the algorithm, as
/// `deployment history list` prints it. It takes at least
/// [`MIN_DIGEST_LENGTH`] characters of the digest, so that nothing, or the
/// algorithm on its own, doesn't point at the only image there is.
fn find_deploy(
	deploys: Vec<DeploymentDeployHistory>,
	given: &str,
) -> Result<DeploymentDeployHistory, AppError> {
	let hash = given.split_once(':').map_or(given, |(_, hash)| hash);

	if hash.len() < MIN_DIGEST_LENGTH {
		return Err(AppError::InvalidInput(format!(
			"give at least the first {MIN_DIGEST_LENGTH} characters of the image's digest"
		)));
	}

	let mut matches = deploys
		.into_iter()
		.filter(|deploy| {
			deploy.image_digest.starts_with(given) ||
				deploy
					.image_digest
					.split_once(':')
					.is_some_and(|(_, hash)| hash.starts_with(given))
		})
		.collect::<Vec<_>>();

	if let Some(exact) = matches
		.iter()
		.position(|deploy| deploy.image_digest == given)
	{
		return Ok(matches.swap_remove(exact));
	}

	let mut matches = matches.into_iter();

	match (matches.next(), matches.next()) {
		(Some(deploy), None) => Ok(deploy),
		(None, _) => Err(AppError::NotFound {
			kind: DeploymentDeployHistory::KIND.to_string(),
			name: given.to_string(),
		}),
		(Some(_), Some(_)) => Err(AppError::InvalidInput(format!(
			"more than one {} starts with `{given}`, pass more of its digest",
			DeploymentDeployHistory::KIND
		))),
	}
}

impl Searchable for Deployment {
	type Context = WorkspaceContext;
	type Id = Uuid;
	type Scope = ();

	const KIND: &'static str = "deployment";

	async fn page(
		ctx: &Self::Context,
		_scope: &Self::Scope,
		query: &str,
		page: usize,
	) -> Result<Page<Self>, AppError> {
		let response = make_request(
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: DeploymentSearchParams {
						name: (!query.is_empty()).then(|| query.to_string()),
						..Default::default()
					},
					sort: Default::default(),
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page,
					additional_query: (),
				})
				.build(),
		)
		.await?;

		Ok(Page {
			total: response.headers.total_count.0,
			items: response
				.body
				.deployments
				.into_iter()
				.map(|WithId { id, data }| (id, data))
				.collect(),
		})
	}

	fn name(&self) -> &str {
		&self.name
	}
}
