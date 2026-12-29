use std::path::PathBuf;

use models::iaac::*;
use serde_yaml2::de::YamlDeserializer;
use tokio::fs;

use crate::prelude::*;

/// The module to apply a deployment configuration file to the current workspace
mod deployment;
/// The module to apply a domain configuration file to the current workspace
mod domain;
/// The module to apply a managed URL configuration file to the current
/// workspace
mod managed_url;

/// Apply an IaaC config file to the workspace.
#[derive(Command)]
#[command(form = false)]
pub struct Apply {
	/// The filename of the configuration file to apply
	#[tui(file, short = 'f')]
	pub file: PathBuf,
	/// Dry run the apply command without making any changes
	#[tui(flag, short = 't', alias = "d", alias = "test")]
	pub dry_run: bool,
}

impl Command for Apply {
	type Context = WorkspaceContext;
	type Output = Output<ApiSuccessResponseBody<()>>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			file: path,
			dry_run,
		} = self;

		let file = fs::read_to_string(&path)
			.await
			.map_err(|err| AppError::IaacParseError(err.to_string()))?;

		// A config file is a list of resources, and the whole file is the source of
		// truth for the resources it declares — unknown keys and missing required
		// fields are both errors, so a file can't silently mean something other
		// than what it says.
		let mut deserializer = YamlDeserializer::from_str(&file)
			.map_err(|err| AppError::IaacParseError(err.to_string()))?;
		let resources = serde_path_to_error::deserialize::<_, Vec<IaacResource>>(&mut deserializer)
			.map_err(|err| AppError::IaacParseError(err.to_string()))?;

		for resource in resources {
			// Apply the resource. A dry run still resolves every reference in the
			// file, so anything unresolvable is reported — it just stops short of
			// the create/update call.
			match resource.data {
				IaacResourceData::Deployment(deployment) => {
					deployment::apply(
						&ctx.instance,
						ctx.workspace_id,
						ctx.actor.token().clone(),
						dry_run,
						deployment,
					)
					.await?;
				}
				IaacResourceData::Domain(domain) => {
					domain::apply(
						&ctx.instance,
						ctx.workspace_id,
						ctx.actor.token().clone(),
						dry_run,
						domain,
					)
					.await?;
				}
				IaacResourceData::ManagedUrl(managed_url) => {
					managed_url::apply(
						&ctx.instance,
						ctx.workspace_id,
						ctx.actor.token().clone(),
						dry_run,
						managed_url,
					)
					.await?;
				}
			}
		}

		Ok(Output {
			text: if dry_run {
				format!("File `{}` is valid, no changes applied", path.display())
			} else {
				format!("File `{}` applied successfully", path.display())
			},
			json: ApiSuccessResponseBody::empty(),
		})
	}
}
