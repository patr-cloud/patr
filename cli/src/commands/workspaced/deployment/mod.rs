use std::{
	collections::BTreeMap,
	fmt::{self, Display, Formatter},
	path::Path,
};

use clap::Subcommand;
use inquire::{Select, Text, validator::Validation};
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

/// How much of the value of an environment variable is shown on the list of
/// them, in characters, so that a long one keeps to its line
const MAX_SHOWN_VALUE_LENGTH: usize = 60;

/// A row of the list that the environment variables of a deployment are
/// asked for on: the ones that are set, and below them what can be done
#[derive(Clone, PartialEq)]
enum VariableChoice {
	/// A variable that is set, which picking asks what to do with
	Variable {
		/// The name of the variable
		key: String,
		/// What it is shown as: with its value, or the secret it comes from
		shown: String,
	},
	/// Adds a variable with a value
	Add,
	/// Adds a variable that comes from a secret
	AddFromSecret,
	/// Adds the variables that a dotenv file holds
	Import,
	/// Leaves the list
	Done,
}

impl Display for VariableChoice {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Variable { shown, .. } => shown,
			Self::Add => "+ Add one",
			Self::AddFromSecret => "+ Add one from a secret",
			Self::Import => "+ Import from a file",
			Self::Done => "Done",
		})
	}
}

/// What can be done to an entry that is picked on a list of them
#[derive(Clone, Copy)]
enum EntryAction {
	/// Asks for it again
	Change,
	/// Takes it off the list
	Remove,
	/// Goes back to the list
	Back,
}

impl Display for EntryAction {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(match self {
			Self::Change => "Change it",
			Self::Remove => "Remove it",
			Self::Back => "Back",
		})
	}
}

/// Asks what to do with the entry of a list that was picked, which is named
/// by `entry`. Leaving the question goes back to the list.
fn ask_entry_action(entry: &str) -> Result<EntryAction, AppError> {
	Ok(Select::new(
		entry,
		vec![EntryAction::Change, EntryAction::Remove, EntryAction::Back],
	)
	.without_filtering()
	.prompt_skippable()?
	.unwrap_or(EntryAction::Back))
}

/// Asks for the name of an environment variable to add, which can't be one
/// that is set already. It has none when the question is left.
fn ask_variable_name(
	variables: &BTreeMap<String, EnvironmentVariableValue>,
) -> Result<Option<String>, AppError> {
	Ok(Text::new("Variable name")
		.with_validator(|given: &str| {
			Ok(
				if given.is_empty() || given.contains(|c: char| c == '=' || c.is_whitespace()) {
					Validation::Invalid("Enter a name without spaces or `=`".into())
				} else if variables.contains_key(given) {
					Validation::Invalid(
						format!("`{given}` is already set. Pick it on the list to change it")
							.into(),
					)
				} else {
					Validation::Valid
				},
			)
		})
		.prompt_skippable()?)
}

/// Asks for a secret of the workspace to take an environment variable from,
/// picked from a list. It has none when the list is left, and says so as an
/// `InvalidInput` when the workspace has no secret.
async fn pick_variable_secret(ctx: &WorkspaceContext) -> Result<Option<(Uuid, String)>, AppError> {
	let mut secret = Input::new(None);

	crate::tui::search::<Secret>(ctx, &(), "Secret", &mut secret, true)
		.await
		.map_err(|error| match error {
			AppError::InvalidInput(_) => AppError::InvalidInput(format!(
				"The workspace `{}` has no secret yet",
				ctx.workspace_name
			)),
			error => error,
		})?;

	Ok(secret
		.shown()
		.zip(secret.into_value())
		.map(|(name, id)| (id, name)))
}

/// Asks for changes to the environment variables of a deployment, on a list
/// of the ones that are set so far, each with its value or the secret it
/// comes from. Below them it offers to add one with a value, to add one from
/// a secret picked from the workspace's, and to import the ones a dotenv file
/// holds, which leaves the ones that are set as they are. Picking a variable
/// asks whether to change it or to remove it. A name is only ever set once,
/// so a variable either has a value or comes from a secret.
///
/// `secrets` holds the names of the secrets that `variables` come from, by
/// their IDs. One that isn't in it is shown by its ID.
async fn edit_variables(
	ctx: &WorkspaceContext,
	variables: &mut BTreeMap<String, EnvironmentVariableValue>,
	secrets: &mut BTreeMap<Uuid, String>,
) -> Result<(), AppError> {
	let mut last = VariableChoice::Add;
	let mut help = None::<String>;

	loop {
		let mut options = variables
			.iter()
			.map(|(key, value)| VariableChoice::Variable {
				key: key.clone(),
				shown: match value {
					EnvironmentVariableValue::String(value)
						if value.chars().count() > MAX_SHOWN_VALUE_LENGTH =>
					{
						format!(
							"{key}={}…",
							value
								.chars()
								.take(MAX_SHOWN_VALUE_LENGTH)
								.collect::<String>()
						)
					}
					EnvironmentVariableValue::String(value) => format!("{key}={value}"),
					EnvironmentVariableValue::Secret { from_secret } => {
						match secrets.get(from_secret) {
							Some(secret) => format!("{key} (from secret `{secret}`)"),
							None => format!("{key} (from secret ID `{from_secret}`)"),
						}
					}
				},
			})
			.collect::<Vec<_>>();
		options.extend([
			VariableChoice::Add,
			VariableChoice::AddFromSecret,
			VariableChoice::Import,
			VariableChoice::Done,
		]);
		let cursor = options
			.iter()
			.position(|option| *option == last)
			.unwrap_or_default();

		let mut select = Select::new("Environment variables", options)
			.without_filtering()
			.with_starting_cursor(cursor);
		if let Some(help) = &help {
			select = select.with_help_message(help);
		}

		let Some(picked) = select.prompt_skippable()? else {
			return Ok(());
		};
		help = None;

		if !matches!(picked, VariableChoice::Variable { .. }) {
			last = picked.clone();
		}

		match picked {
			VariableChoice::Variable { key, .. } => match ask_entry_action(&key)? {
				EntryAction::Change => match variables.get(&key) {
					Some(EnvironmentVariableValue::String(value)) => {
						if let Some(value) = Text::new(&format!("Value of {key}"))
							.with_initial_value(value)
							.prompt_skippable()?
						{
							variables.insert(key, EnvironmentVariableValue::String(value));
						}
					}
					_ => match pick_variable_secret(ctx).await {
						Ok(Some((from_secret, name))) => {
							secrets.insert(from_secret, name);
							variables.insert(key, EnvironmentVariableValue::Secret { from_secret });
						}
						Ok(None) => {}
						Err(AppError::InvalidInput(message)) => help = Some(message),
						Err(error) => return Err(error),
					},
				},
				EntryAction::Remove => {
					variables.remove(&key);
				}
				EntryAction::Back => {}
			},
			VariableChoice::Add => {
				let Some(key) = ask_variable_name(variables)? else {
					continue;
				};
				let Some(value) = Text::new(&format!("Value of {key}")).prompt_skippable()? else {
					continue;
				};

				variables.insert(key, EnvironmentVariableValue::String(value));
			}
			VariableChoice::AddFromSecret => {
				let (from_secret, name) = match pick_variable_secret(ctx).await {
					Ok(Some(secret)) => secret,
					Ok(None) => continue,
					Err(AppError::InvalidInput(message)) => {
						help = Some(message);

						continue;
					}
					Err(error) => return Err(error),
				};
				let Some(key) = ask_variable_name(variables)? else {
					continue;
				};

				secrets.insert(from_secret, name);
				variables.insert(key, EnvironmentVariableValue::Secret { from_secret });
			}
			VariableChoice::Import => {
				let mut file = Input::new(None);
				crate::tui::file("File", &mut file)?;

				let Some(file) = file.into_value() else {
					continue;
				};

				match read_env_file(&file) {
					Ok(read) => {
						let read = read.into_iter().collect::<BTreeMap<_, _>>();
						let found = read.len();
						let before = variables.len();

						for (key, value) in read {
							variables
								.entry(key)
								.or_insert(EnvironmentVariableValue::String(value));
						}

						let imported = variables.len() - before;

						help = Some(match found - imported {
							0 => format!("Imported {imported} from `{}`", file.display()),
							1 => format!(
								"Imported {imported} from `{}`. 1 was already set, and is left as \
								 it is",
								file.display()
							),
							left => format!(
								"Imported {imported} from `{}`. {left} were already set, and are \
								 left as they are",
								file.display()
							),
						});
					}
					Err(AppError::InvalidInput(message)) => help = Some(message),
					Err(error) => return Err(error),
				}
			}
			VariableChoice::Done => return Ok(()),
		}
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
