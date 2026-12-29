use futures::{StreamExt, TryStreamExt, stream};
use models::api::workspace::deployment::*;

use crate::prelude::*;

/// Print the logs of a deployment
#[derive(Command)]
#[command(validate = check)]
pub struct DeploymentLogs {
	/// The deployment to print the logs of
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// How many of the most recent lines to print
	#[tui(number, short = 'n', alias = "tail", default = 100, validate = check_limit)]
	pub limit: u32,
	/// Only print the lines that contain this
	#[tui(text, short = 's')]
	pub search: Option<String>,
	/// Keep printing new lines as they are logged
	#[tui(flag, short = 'f')]
	pub follow: bool,
}

/// Checks that `--limit` is one the API takes
fn check_limit(limit: &u32) -> Result<(), AppError> {
	if (1..=500).contains(limit) {
		return Ok(());
	}

	Err(AppError::InvalidInput(
		"must be between 1 and 500".to_string(),
	))
}

/// Refuses `--search` with `--follow`, since only the lines already on
/// record can be searched
fn check(command: &DeploymentLogs) -> Result<(), AppError> {
	if command.follow && command.search.is_some() {
		return Err(
			AppError::InvalidInput("can't be given with `--follow`".to_string())
				.for_flag("--search"),
		);
	}

	Ok(())
}

impl Command for DeploymentLogs {
	type Context = WorkspaceContext;
	type Output = Stream<DeploymentLog>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			limit,
			search,
			follow,
		} = self;

		let text = |line: &DeploymentLog| format_log_line(line.timestamp, &line.log);

		if !follow {
			let lines = make_request(
				&ctx.instance,
				ApiRequest::<GetDeploymentLogsRequest>::builder()
					.path(GetDeploymentLogsPath {
						workspace_id: ctx.workspace_id,
						deployment_id,
					})
					.query(GetDeploymentLogsQuery {
						end_time: None,
						limit: Some(limit),
						search,
					})
					.headers(GetDeploymentLogsRequestHeaders {
						authorization: ctx.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await?
			.body
			.logs;

			return Ok(Stream {
				items: stream::iter(lines.into_iter().map(Ok)).boxed(),
				text,
			});
		}

		let messages = make_stream_request(
			&ctx.instance,
			ApiRequest::<StreamDeploymentLogsRequest>::builder()
				.path(StreamDeploymentLogsPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.query(StreamDeploymentLogsQuery {
					start_time: None,
					limit: Some(limit),
				})
				.headers(StreamDeploymentLogsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Stream {
			items: messages
				.map_ok(|StreamDeploymentLogsServerMsg::LogData { logs }| {
					stream::iter(logs.into_iter().map(Ok))
				})
				.map_err(AppError::from)
				.try_flatten()
				.boxed(),
			text,
		})
	}
}
