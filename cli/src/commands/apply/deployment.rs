use std::fs;

use models::{
	api::workspace::{container_registry::*, deployment::*, runner::*},
	iaac::*,
	utils::BearerToken,
};

use crate::prelude::*;

/// Render a [`DeploymentRegistry`] as the image reference a user would write —
/// `registry/image` for external registries, `registry/workspace/repository`
/// for Patr's, on the registry host of the instance it is on.
///
/// A [`DeploymentRegistry`] only carries the repository's ID, so this looks the
/// name up.
async fn describe_registry(
	instance: &Instance,
	workspace_id: Uuid,
	token: &BearerToken,
	registry: &DeploymentRegistry,
) -> Result<String, AppError> {
	Ok(match registry {
		DeploymentRegistry::Internal { repository_id } => {
			let repository = make_request(
				instance,
				ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
					.path(GetContainerRepositoryInfoPath {
						workspace_id,
						repository_id: *repository_id,
					})
					.headers(GetContainerRepositoryInfoRequestHeaders {
						authorization: token.clone(),
						user_agent: constants::USER_AGENT,
					})
					.build(),
			)
			.await?
			.body
			.repository
			.name;

			format!("{}/{workspace_id}/{repository}", instance.registry())
		}
		DeploymentRegistry::External {
			registry,
			image_name,
		} => format!("{registry}/{image_name}"),
	})
}

/// Apply an IaaC deployment resource — creating the deployment on Patr and
/// associating it with a runner + registry image.
pub async fn apply(
	instance: &Instance,
	workspace_id: Uuid,
	token: BearerToken,
	dry_run: bool,
	IaacDeployment {
		id,
		name,
		image,
		runner,
		deploy_on_push,
		min_horizontal_scale,
		max_horizontal_scale,
		ports,
		environment_variables,
		startup_probe,
		liveness_probe,
		config_mounts,
	}: IaacDeployment,
) -> Result<(), AppError> {
	let IaacDeploymentImage {
		registry,
		repository,
		tag: image_tag,
	} = image.resolve_value()?;

	let registry = if registry == instance.registry() {
		// A Patr image is written `{registry}/{workspace}/{repo}` (that's
		// the path the registry itself serves), but a repository's name
		// is only the part after the workspace. Strip the workspace
		// segment when there is one — leaving it in would look for a
		// repository named `{workspace}/{repo}`, which never matches.
		let repository = match repository.split_once('/') {
			Some((prefix, rest)) => match Uuid::parse_str(prefix) {
				Ok(prefix) if prefix == workspace_id => rest.to_string(),
				// Applying a file to a workspace it wasn't written for. The
				// image doesn't exist here, so say that rather than letting
				// the lookup fail with a confusing name.
				Ok(prefix) => {
					return Err(AppError::IaacError(IaacError::ResourceNotFound(format!(
						concat!(
							"the image for `{}` is in workspace `{}`, ",
							"but this is being applied to workspace `{}`"
						),
						rest, prefix, workspace_id
					))));
				}
				// Repository names can contain slashes, so anything that
				// isn't a workspace ID is part of the name.
				Err(_) => repository,
			},
			None => repository,
		};

		let repository_id = make_request(
			instance,
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath { workspace_id })
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: token.clone(),
					user_agent: constants::USER_AGENT,
				})
				.query(ListResourceQuery {
					search: ContainerRepositorySearchParams {
						name: Some(repository.clone()),
						..Default::default()
					},
					sort: Default::default(),
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page: 0,
					additional_query: (),
				})
				.build(),
		)
		.await?
		.body
		.repositories
		.into_iter()
		.find(|repo| repo.name == repository)
		.map(|repo| repo.id)
		.ok_or_else(|| {
			AppError::IaacError(IaacError::ResourceNotFound(format!(
				"Container repository '{repository}' not found in workspace",
			)))
		})?;
		DeploymentRegistry::Internal { repository_id }
	} else {
		DeploymentRegistry::External {
			registry,
			image_name: repository,
		}
	};

	let runner = runner.resolve_value()?;
	let runner = make_request(
		instance,
		ApiRequest::<ListRunnersForWorkspaceRequest>::builder()
			.path(ListRunnersForWorkspacePath { workspace_id })
			.headers(ListRunnersForWorkspaceRequestHeaders {
				authorization: token.clone(),
				user_agent: constants::USER_AGENT,
			})
			.query(ListResourceQuery {
				search: RunnerSearchParams {
					name: Some(runner.clone()),
					..Default::default()
				},
				sort: Default::default(),
				count: ListResourceQuery::DEFAULT_PAGE_SIZE,
				page: 0,
				additional_query: (),
			})
			.build(),
	)
	.await?
	.body
	.runners
	.into_iter()
	.find(|r| r.name == runner)
	.map(|runner| runner.id)
	.ok_or_else(|| {
		AppError::IaacError(IaacError::ResourceNotFound(format!(
			"Runner '{runner}' not found in workspace"
		)))
	})?;

	let name = name.resolve_value()?;

	let deployment_id = make_request(
		instance,
		ApiRequest::<ListDeploymentRequest>::builder()
			.path(ListDeploymentPath { workspace_id })
			.headers(ListDeploymentRequestHeaders {
				authorization: token.clone(),
				user_agent: constants::USER_AGENT,
			})
			.query(ListResourceQuery {
				search: DeploymentSearchParams {
					name: Some(name.clone()),
					..Default::default()
				},
				sort: Default::default(),
				count: ListResourceQuery::DEFAULT_PAGE_SIZE,
				page: 0,
				additional_query: (),
			})
			.build(),
	)
	.await?
	.body
	.deployments
	.into_iter()
	.find(|d| d.name == name)
	.map(|d| d.id);

	let running_details = DeploymentRunningDetails {
		deploy_on_push: deploy_on_push.resolve_value()?,
		min_horizontal_scale: min_horizontal_scale.resolve_value()?,
		max_horizontal_scale: max_horizontal_scale.resolve_value()?,
		ports: ports.into_inner(),
		environment_variables: environment_variables
			.into_inner()
			.into_iter()
			.map(|(key, value)| Ok((key, value.resolve_value()?)))
			.collect::<Result<_, IaacError>>()?,
		startup_probe,
		liveness_probe,
		config_mounts: config_mounts
			.into_iter()
			.map(|(key, mount)| {
				(
					key,
					Base64String::from_string(fs::read_to_string(&mount).unwrap_or(mount)),
				)
			})
			.collect(),
		volumes: Default::default(),
	};

	// If an ID is provided, specifically use that. Otherwise, use the found
	// deployment ID by name.
	if let Some(deployment_id) = id.or(deployment_id) {
		// The update route takes the whole object and rewrites every field, so
		// anything the config file can't describe has to be read back and sent
		// as-is, or applying would revert it. Machine type and volumes aren't
		// part of the IaaC schema.
		let existing = make_request(
			instance,
			ApiRequest::<GetDeploymentInfoRequest>::builder()
				.path(GetDeploymentInfoPath {
					workspace_id,
					deployment_id,
				})
				.headers(GetDeploymentInfoRequestHeaders {
					authorization: token.clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		// The update route has no registry field — an image can only move
		// within the registry the deployment was created against.
		if existing.deployment.registry != registry {
			return Err(AppError::IaacError(IaacError::Unsupported(format!(
				concat!(
					"deployment `{}` runs `{}`, but the config file asks for `{}`. ",
					"A deployment's registry can't be changed after it is created — ",
					"delete the deployment and apply again to move it."
				),
				name,
				describe_registry(
					instance,
					workspace_id,
					&token,
					&existing.deployment.registry
				)
				.await?,
				describe_registry(instance, workspace_id, &token, &registry).await?,
			))));
		}

		let body = UpdateDeploymentRequest {
			name: name.clone(),
			image_tag,
			runner,
			machine_type: existing.deployment.machine_type,
			running_details: DeploymentRunningDetails {
				volumes: existing.running_details.volumes,
				..running_details
			},
		};

		if dry_run {
			eprintln!("Would update existing deployment `{name}` with ID `{deployment_id}`");
			return Ok(());
		}

		eprintln!("Updating existing deployment `{name}` with ID `{deployment_id}`");

		make_request(
			instance,
			ApiRequest::<UpdateDeploymentRequest>::builder()
				.path(UpdateDeploymentPath {
					workspace_id,
					deployment_id,
				})
				.headers(UpdateDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(body)
				.build(),
		)
		.await?;

		eprintln!("Deployment `{name}` (with ID `{deployment_id}`) updated");
	} else {
		// If no ID is provided and no deployment is found by name, create a new
		// deployment. The machine type isn't part of the IaaC schema, so a new
		// deployment lands on whichever one the workspace lists first.
		let machine_type = make_request(
			instance,
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath { workspace_id })
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body
		.machine_types
		.into_iter()
		.next()
		.ok_or_else(|| {
			AppError::IaacError(IaacError::ResourceNotFound(
				"No deployment machine types found in workspace".to_string(),
			))
		})?
		.id;

		if dry_run {
			eprintln!("Would create new deployment `{name}`");
			return Ok(());
		}

		eprintln!("Creating new deployment `{name}`");

		let response = make_request(
			instance,
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath { workspace_id })
				.headers(CreateDeploymentRequestHeaders {
					authorization: token.clone(),
					user_agent: constants::USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: name.clone(),
					registry,
					image_tag,
					runner,
					machine_type,
					running_details,
					deploy_on_create: true,
				})
				.build(),
		)
		.await?;

		eprintln!(
			"Deployment `{name}` created with ID `{}`",
			response.body.id.id
		);
	}

	Ok(())
}
