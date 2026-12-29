use futures::{StreamExt, TryStreamExt, stream};
use models::api::workspace::runner::*;

use crate::prelude::*;

/// Print the logs of a runner
#[derive(Command)]
#[command(validate = check)]
pub struct RunnerLogs {
	/// The runner to print the logs of
	#[tui(search = Runner, positional)]
	pub runner: Uuid,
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
fn check(command: &RunnerLogs) -> Result<(), AppError> {
	if command.follow && command.search.is_some() {
		return Err(
			AppError::InvalidInput("can't be given with `--follow`".to_string())
				.for_flag("--search"),
		);
	}

	Ok(())
}

impl Command for RunnerLogs {
	type Context = WorkspaceContext;
	type Output = Stream<RunnerLog>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			runner: runner_id,
			limit,
			search,
			follow,
		} = self;

		let text = |line: &RunnerLog| format_log_line(line.timestamp, &line.log);

		if !follow {
			let lines = make_request(
				&ctx.instance,
				ApiRequest::<GetRunnerLogsRequest>::builder()
					.path(GetRunnerLogsPath {
						workspace_id: ctx.workspace_id,
						runner_id,
					})
					.query(GetRunnerLogsQuery {
						end_time: None,
						limit: Some(limit),
						search,
					})
					.headers(GetRunnerLogsRequestHeaders {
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
			ApiRequest::<StreamRunnerLogsRequest>::builder()
				.path(StreamRunnerLogsPath {
					workspace_id: ctx.workspace_id,
					runner_id,
				})
				.query(StreamRunnerLogsQuery {
					start_time: None,
					limit: Some(limit),
				})
				.headers(StreamRunnerLogsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		Ok(Stream {
			items: messages
				.map_ok(|StreamRunnerLogsServerMsg::LogData { logs }| {
					stream::iter(logs.into_iter().map(Ok))
				})
				.map_err(AppError::from)
				.try_flatten()
				.boxed(),
			text,
		})
	}
}
