use std::path::Path;

use clap::Subcommand;
use models::api::workspace::deployment::*;

pub use self::{
	create::CreateDeploymentArgs,
	delete::DeleteDeploymentArgs,
	info::DeploymentInfoArgs,
	list::ListDeploymentsArgs,
	logs::DeploymentLogsArgs,
	start::StartDeploymentArgs,
	stop::StopDeploymentArgs,
	update::UpdateDeploymentArgs,
};
use crate::prelude::*;

/// Create a new deployment
mod create;
/// Delete a deployment
mod delete;
/// Print info about a deployment
mod info;
/// List all deployments in the workspace
mod list;
/// Print the logs of a deployment
mod logs;
/// Start a deployment
mod start;
/// Stop a deployment
mod stop;
/// Change a deployment
mod update;

/// The largest file a config mount can hold, which is the largest the
/// dashboard takes
const MAX_CONFIG_MOUNT_SIZE: usize = 1024 * 1024;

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
			.for_flag("--env-file")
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
