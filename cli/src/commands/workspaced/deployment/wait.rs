use models::api::workspace::deployment::*;

use super::wait_for_status;
use crate::prelude::*;

/// The deployment status that `--for` was given, spelled as the API spells
/// it, or with a `-` for each `_`
fn parse_status(given: &str) -> Result<DeploymentStatus, AppError> {
	match given.replace('-', "_").parse::<DeploymentStatus>() {
		Ok(status) if status != DeploymentStatus::Observed(ObservedDeploymentStatus::Unknown) => {
			Ok(status)
		}
		_ => Err(AppError::InvalidInput(format!(
			"`{given}` isn't a deployment status. `patr deployment info` shows the status a \
			 deployment is in"
		))
		.for_flag("--for")),
	}
}

/// Refuses a `--for` that isn't a deployment status
fn check(command: &WaitForDeployment) -> Result<(), AppError> {
	for status in &command.r#for {
		parse_status(status)?;
	}

	Ok(())
}

/// Wait for a deployment to be in a status
#[derive(Command)]
#[command(form = false, validate = check)]
pub struct WaitForDeployment {
	/// The deployment to wait for
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// The statuses to wait for the deployment to be in any one of, such as
	/// `running`, `stopped` or `crashing`
	///
	/// `deployment info` shows the status a deployment is in. It waits
	/// whatever other status the deployment goes through on the way, for up
	/// to `--timeout`.
	#[tui(list(text))]
	pub r#for: Vec<String>,
	/// The most seconds to wait for, after which the command fails (defaults
	/// to 300)
	#[tui(number, default = 300, validate = at_least_one_second)]
	pub timeout: u64,
	/// Wait for as long as it takes
	#[tui(flag)]
	pub no_timeout: bool,
}

impl Command for WaitForDeployment {
	type Context = WorkspaceContext;
	type Output = Output<GetDeploymentInfoResponse>;

	async fn prepare(inputs: &mut Inputs<Self>, _ctx: &Self::Context) -> Result<(), AppError> {
		check_timeout(&inputs.timeout, &inputs.no_timeout)
	}

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			r#for: statuses,
			timeout,
			no_timeout,
		} = self;

		let statuses = statuses
			.iter()
			.map(|status| parse_status(status))
			.collect::<Result<Vec<_>, _>>()?;

		let response = wait_for_status(
			ctx,
			deployment_id,
			&statuses,
			(!no_timeout).then_some(timeout),
		)
		.await?;

		Ok(Output {
			text: format!(
				"`{}` is {}",
				response.deployment.name,
				response.deployment.status.to_string().replace('_', " ")
			),
			json: response,
		})
	}
}
