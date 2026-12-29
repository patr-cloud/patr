use std::collections::HashMap;

use comfy_table::Table;
use models::api::workspace::{container_registry::*, deployment::*, runner::*, secret::*};

use crate::prelude::*;

/// Print info about a deployment
#[derive(Command)]
pub struct DeploymentInfo {
	/// The deployment to print info about
	#[tui(search = Deployment, positional)]
	pub deployment: Uuid,
}

impl Command for DeploymentInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetDeploymentInfoResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			deployment: deployment_id,
		} = self;

		let response = make_request(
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
		.body;

		let deployment = &response.deployment;
		let running_details = &response.running_details;

		let runner_name = match make_request(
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
			Ok(response) => response.body.runner.data.name,
			Err(AppError::ApiError {
				error: ErrorType::Unauthorized | ErrorType::ResourceDoesNotExist,
				..
			}) => format!("ID `{}`", deployment.runner),
			Err(err) => return Err(err),
		};

		let image_name = match &deployment.registry {
			DeploymentRegistry::Internal { repository_id } => {
				let repo_name = match make_request::<GetContainerRepositoryInfoRequest>(
					&ctx.instance,
					ApiRequest::builder()
						.path(GetContainerRepositoryInfoPath {
							workspace_id: ctx.workspace_id,
							repository_id: *repository_id,
						})
						.headers(GetContainerRepositoryInfoRequestHeaders {
							authorization: ctx.actor.token().clone(),
							user_agent: constants::USER_AGENT,
						})
						.build(),
				)
				.await
				.map_err(AppError::from)
				{
					Ok(response) => response.body.repository.name,
					Err(AppError::ApiError {
						error: ErrorType::Unauthorized | ErrorType::ResourceDoesNotExist,
						..
					}) => repository_id.to_string(),
					Err(err) => return Err(err),
				};

				format!(
					"{}/{}/{}:{}",
					ctx.instance.registry(),
					ctx.workspace_id,
					repo_name,
					deployment.image_tag
				)
			}
			DeploymentRegistry::External {
				registry,
				image_name,
			} => {
				format!(
					"{}{}:{}",
					if registry != "docker.io" {
						format!("{registry}/")
					} else {
						Default::default()
					},
					image_name,
					deployment.image_tag
				)
			}
		};

		let mut secrets = HashMap::<Uuid, String>::new();

		for secret_id in running_details
			.environment_variables
			.values()
			.filter_map(EnvironmentVariableValue::secret_id)
		{
			if secrets.contains_key(&secret_id) {
				continue;
			}

			let source = match make_request(
				&ctx.instance,
				ApiRequest::<GetSecretInfoRequest>::builder()
					.path(GetSecretInfoPath {
						workspace_id: ctx.workspace_id,
						secret_id,
					})
					.headers(GetSecretInfoRequestHeaders {
						authorization: ctx.actor.token().clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await
			.map_err(AppError::from)
			{
				Ok(response) => format!("from secret `{}`", response.body.secret.data.name),
				Err(AppError::ApiError {
					error: ErrorType::Unauthorized | ErrorType::ResourceDoesNotExist,
					..
				}) => format!("from secret ID `{secret_id}`"),
				Err(err) => return Err(err),
			};

			secrets.insert(secret_id, source);
		}

		let mut table = Table::new();
		table.add_row(["ID".to_string(), deployment.id.to_string()]);
		table.add_row(["Name".to_string(), deployment.name.clone()]);
		table.add_row([
			"Status".to_string(),
			match deployment.status {
				DeploymentStatus::Observed(ObservedDeploymentStatus::Running) => "✅ Running",
				DeploymentStatus::Observed(ObservedDeploymentStatus::Deploying) => "🟡 Deploying",
				DeploymentStatus::Observed(ObservedDeploymentStatus::Stopped) => "🟧 Stopped",
				DeploymentStatus::Observed(ObservedDeploymentStatus::Errored) => "❌ Errored",
				DeploymentStatus::Unreachable => "❓ Runner offline",
				DeploymentStatus::Observed(ObservedDeploymentStatus::Crashing) => "💥 Crashing",
				DeploymentStatus::Observed(ObservedDeploymentStatus::HealthCheckFailing) => {
					"🩺 Health check failing"
				}
				DeploymentStatus::Observed(ObservedDeploymentStatus::ImagePullFailed) => {
					"📦 Image pull failed"
				}
				DeploymentStatus::Observed(ObservedDeploymentStatus::InvalidArchitecture) => {
					"🧩 Invalid architecture"
				}
				DeploymentStatus::Stopping => "🟠 Stopping",
				DeploymentStatus::Observed(ObservedDeploymentStatus::Unknown) => "❔ Unknown",
			}
			.to_string(),
		]);
		table.add_row(["Image".to_string(), image_name]);
		table.add_row([
			"Current Image ID".to_string(),
			deployment
				.current_live_digest
				.clone()
				.unwrap_or_else(|| "-".to_string()),
		]);
		table.add_row(["Runner".to_string(), runner_name]);
		table.add_row([
			"Scale".to_string(),
			if running_details.min_horizontal_scale == running_details.max_horizontal_scale {
				running_details.min_horizontal_scale.to_string()
			} else {
				format!(
					"{} to {}",
					running_details.min_horizontal_scale, running_details.max_horizontal_scale
				)
			},
		]);
		table.add_row([
			"Deploy On Push".to_string(),
			running_details.deploy_on_push.to_string(),
		]);
		if !running_details.ports.is_empty() {
			table.add_row([
				"Ports".to_string(),
				running_details
					.ports
					.iter()
					.map(|(port, port_type)| format!("{port} ({port_type})"))
					.collect::<Vec<_>>()
					.join("\n"),
			]);
		}
		if !running_details.environment_variables.is_empty() {
			table.add_row([
				"Environment Variables".to_string(),
				running_details
					.environment_variables
					.iter()
					.map(|(key, value)| match value {
						EnvironmentVariableValue::String(value) => {
							format!("{key}={}", sanitise(value))
						}
						EnvironmentVariableValue::Secret { from_secret } => format!(
							"{key} ({})",
							secrets
								.get(from_secret)
								.cloned()
								.unwrap_or_else(|| format!("from secret ID `{from_secret}`"))
						),
					})
					.collect::<Vec<_>>()
					.join("\n"),
			]);
		}
		if let Some(probe) = &running_details.startup_probe {
			table.add_row([
				"Startup Probe".to_string(),
				format!("port {}, path {}", probe.port, probe.path),
			]);
		}
		if let Some(probe) = &running_details.liveness_probe {
			table.add_row([
				"Liveness Probe".to_string(),
				format!("port {}, path {}", probe.port, probe.path),
			]);
		}
		if !running_details.config_mounts.is_empty() {
			table.add_row([
				"Config Mounts".to_string(),
				running_details
					.config_mounts
					.keys()
					.cloned()
					.collect::<Vec<_>>()
					.join("\n"),
			]);
		}
		if !running_details.volumes.is_empty() {
			table.add_row([
				"Volumes".to_string(),
				running_details
					.volumes
					.keys()
					.cloned()
					.collect::<Vec<_>>()
					.join("\n"),
			]);
		}

		Ok(Output {
			text: table.to_string(),
			json: response,
		})
	}
}
