use models::api::workspace::deployment::*;
use serde::Serialize;

use crate::prelude::*;

/// JSON output of `patr deployment config-mount`
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigMountOutput {
	/// Where the container sees the file
	pub path: String,
	/// What the file holds
	pub contents: Base64String,
}

/// Print what a config mount of a deployment holds
///
/// The contents are written exactly as they are, so that they can be
/// redirected to a file, edited and set again with `deployment update
/// --config-mount PATH=FILE`.
#[derive(Command)]
pub struct DeploymentConfigMount {
	/// The deployment the config mount is of
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
	/// Where the container sees the file
	#[tui(text, short = 'p')]
	pub path: String,
}

impl Command for DeploymentConfigMount {
	type Context = WorkspaceContext;
	type Output = Bytes<ConfigMountOutput>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
			path,
		} = self;

		let contents = make_request(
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
		.running_details
		.config_mounts
		.remove(&path)
		.ok_or_else(|| AppError::NotFound {
			kind: "config mount".to_string(),
			name: path.clone(),
		})?;

		Ok(Bytes {
			bytes: contents.clone().into_vec(),
			json: ConfigMountOutput { path, contents },
		})
	}
}
