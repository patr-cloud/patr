use models::api::workspace::{deployment::*, runner::*};

use super::{check_wait, wait_for_status};
use crate::prelude::*;

/// Start a deployment
#[derive(Command)]
pub struct StartDeployment {
	/// The deployment to start
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// Wait until the deployment is running
	///
	/// It waits whatever status the deployment goes through on the way, for
	/// up to `--timeout`.
	#[tui(flag)]
	pub wait: bool,
	/// The most seconds `--wait` waits for, after which the command fails
	/// (defaults to 300)
	#[tui(number, default = 300, validate = at_least_one_second)]
	pub timeout: u64,
	/// Let `--wait` wait for as long as it takes
	#[tui(flag)]
	pub no_timeout: bool,
}

impl Command for StartDeployment {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn prepare(inputs: &mut Inputs<Self>, _ctx: &Self::Context) -> Result<(), AppError> {
		check_wait(&inputs.wait, &inputs.timeout, &inputs.no_timeout)
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			wait,
			timeout,
			no_timeout,
		} = self;

		let deployment = make_request(
			&ctx.instance,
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
		.body
		.deployment
		.data;

		let runner = match make_request(
			&ctx.instance,
			ApiRequest::<GetRunnerInfoRequest>::builder()
				.path(GetRunnerInfoPath {
					workspace_id: ctx.workspace_id,
					runner_id: deployment.runner,
				})
				.headers(GetRunnerInfoRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await
		.map_err(AppError::from)
		{
			Ok(response) => Some(response.body.runner.data),
			Err(AppError::ApiError {
				error: ErrorType::Unauthorized,
				..
			}) => None,
			Err(err) => return Err(err),
		};

		make_request(
			&ctx.instance,
			ApiRequest::<StartDeploymentRequest>::builder()
				.path(StartDeploymentPath {
					workspace_id: ctx.workspace_id,
					deployment_id,
				})
				.query(StartDeploymentQuery {
					force_restart: false,
				})
				.headers(StartDeploymentRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?;

		if wait {
			wait_for_status(
				ctx,
				deployment_id,
				&[DeploymentStatus::Observed(
					ObservedDeploymentStatus::Running,
				)],
				(!no_timeout).then_some(timeout),
			)
			.await?;

			return Ok(Output {
				text: match runner {
					Some(runner) => format!(
						"\"{}\" is running on the runner \"{}\".",
						deployment.name, runner.name
					),
					None => format!("\"{}\" is running.", deployment.name),
				},
				json: ApiSuccessResponseBody::empty(),
			});
		}

		Ok(Output {
			text: match runner {
				Some(runner) if runner.connected => format!(
					"Start requested. The runner \"{}\" will deploy \"{}\".",
					runner.name, deployment.name
				),
				Some(runner) => format!(
					concat!(
						"Start requested. The runner \"{}\" is offline, so \"{}\" ",
						"will start once it reconnects.",
					),
					runner.name, deployment.name
				),
				None => "Start requested.".to_string(),
			},
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
