use clap::ValueEnum;
use models::api::workspace::runner::*;

use crate::prelude::*;

/// Whether a runner is connected, as it can be waited for to be
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "kebab-case")]
pub enum RunnerConnection {
	/// The runner is connected
	Connected,
	/// The runner is not connected
	Disconnected,
}

/// Wait for a runner to connect or disconnect
#[derive(Command)]
#[command(form = false)]
pub struct WaitForRunner {
	/// The runner to wait for
	#[tui(search = Runner, positional)]
	pub runner: Uuid,
	/// What to wait for the runner to be, for up to `--timeout`
	#[tui(select)]
	pub r#for: RunnerConnection,
	/// The most seconds to wait for, after which the command fails (defaults
	/// to 300)
	#[tui(number, default = 300, validate = at_least_one_second)]
	pub timeout: u64,
	/// Wait for as long as it takes
	#[tui(flag)]
	pub no_timeout: bool,
}

impl Command for WaitForRunner {
	type Context = WorkspaceContext;
	type Output = Output<GetRunnerInfoResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, _ctx: &Self::Context) -> Result<(), AppError> {
		check_timeout(&inputs.timeout, &inputs.no_timeout)
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			runner: runner_id,
			r#for: connection,
			timeout,
			no_timeout,
		} = self;

		let shown = |connected: bool| {
			if connected {
				"connected"
			} else {
				"disconnected"
			}
		};

		let response = wait_for(
			ctx,
			&[shown(connection == RunnerConnection::Connected).to_string()],
			(!no_timeout).then_some(timeout),
			async || {
				let response = make_request(
					&ctx.instance,
					ApiRequest::<GetRunnerInfoRequest>::builder()
						.path(GetRunnerInfoPath {
							workspace_id: ctx.workspace_id,
							runner_id,
						})
						.headers(GetRunnerInfoRequestHeaders {
							authorization: ctx.actor.token().clone(),
							user_agent: constants::USER_AGENT,
						})
						.build(),
				)
				.await?
				.body;
				let name = response.runner.name.clone();
				let status = shown(response.runner.connected).to_string();

				Ok((response, name, status))
			},
		)
		.await?;

		Ok(Output {
			text: format!(
				"`{}` is {}",
				response.runner.name,
				shown(response.runner.connected)
			),
			json: response,
		})
	}
}
