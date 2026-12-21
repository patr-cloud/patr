use std::collections::{BTreeMap, BTreeSet};

use models::api::workspace::{
	GetResourcesInfoPath,
	GetResourcesInfoRequest,
	GetResourcesInfoRequestHeaders,
	ResourceInfo,
	container_registry::ContainerRepository,
	deployment::Deployment,
	domain::WorkspaceDomain,
	rbac::{role::*, user::RoleBindingGrant},
	runner::Runner,
	secret::Secret,
};

use crate::prelude::*;

/// The types of resource `--on` takes by name or ID, as an error lists them
const RESOURCE_TYPES: &str = "deployment, runner, repository, secret, domain or managed-url";

/// What a type of resource is written as, both in `--on` and in a binding
/// that is printed. `--on` puts a `/` between it and the name, and a printed
/// binding a space
fn resource_type_name(resource_type: ResourceType) -> &'static str {
	match resource_type {
		ResourceType::Workspace => "workspace",
		ResourceType::Project => "project",
		ResourceType::Runner => "runner",
		ResourceType::Deployment => "deployment",
		ResourceType::ContainerRegistryRepository => "repository",
		ResourceType::Secret => "secret",
		ResourceType::Domain => "domain",
		ResourceType::ManagedURL => "managed-url",
		ResourceType::Role => "role",
		ResourceType::ServiceAccount => "service-account",
	}
}

/// Finds the resource a role is granted on or revoked from, which is what
/// `--on` was given. It is `workspace` for the whole workspace, a resource
/// written as its type and its name or ID with a `/` between them, such as
/// `deployment/web`, or the ID of a resource on its own.
pub async fn resolve_binding_resource(
	ctx: &WorkspaceContext,
	given: &str,
) -> Result<Uuid, AppError> {
	if given == "workspace" {
		return Ok(ctx.workspace_id);
	}

	let Some((resource_type, name)) = given.split_once('/') else {
		return given.parse::<Uuid>().map_err(|_| {
			AppError::InvalidInput(format!(
				"`{given}` isn't `workspace`, a resource written as TYPE/NAME, or the ID of a \
				 resource. TYPE is one of {RESOURCE_TYPES}"
			))
			.for_flag("--on")
		});
	};

	let resource_id = match resource_type {
		"deployment" => crate::tui::resolve::<Deployment>(ctx, &(), name).await,
		"runner" => crate::tui::resolve::<Runner>(ctx, &(), name).await,
		"repository" => crate::tui::resolve::<ContainerRepository>(ctx, &(), name).await,
		"secret" => crate::tui::resolve::<Secret>(ctx, &(), name).await,
		"domain" => crate::tui::resolve::<WorkspaceDomain>(ctx, &(), name).await,
		"managed-url" => name.parse::<Uuid>().map_err(|_| {
			AppError::InvalidInput(format!(
				"a managed URL is given by its ID, which `{name}` isn't"
			))
		}),
		_ => Err(AppError::InvalidInput(format!(
			"`{resource_type}` isn't a type of resource. Use one of {RESOURCE_TYPES}"
		))),
	};

	resource_id.map_err(|error| error.for_flag("--on"))
}

/// Gets the name of every role in the workspace, by its ID, to print bindings
/// with. Without the permission to view roles there are none, and a binding
/// is printed with the ID of its role.
pub async fn role_names(ctx: &WorkspaceContext) -> Result<BTreeMap<Uuid, String>, AppError> {
	let mut roles = BTreeMap::new();
	let mut start = 0;

	loop {
		let response = match make_request(
			ApiRequest::<ListAllRolesRequest>::builder()
				.path(ListAllRolesPath {
					workspace_id: ctx.workspace_id,
				})
				.headers(ListAllRolesRequestHeaders {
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
		.await
		.map_err(AppError::from)
		{
			Ok(response) => response,
			Err(AppError::ApiError {
				error: ErrorType::Unauthorized,
				..
			}) => return Ok(roles),
			Err(err) => return Err(err),
		};

		start += response.body.roles.len();
		roles.extend(
			response
				.body
				.roles
				.into_iter()
				.map(|WithId { id, data }| (id, data.name)),
		);

		if start >= response.headers.total_count.0 {
			break;
		}
	}

	Ok(roles)
}

/// Gets what each of the resources is printed as in a binding, by its ID:
/// `workspace` for the workspace itself, and its type and name for any other,
/// such as `deployment web`. A resource without a name is printed with its
/// ID in place of one. A resource that isn't in the workspace any more is
/// left out, and a binding on it is printed with the ID alone.
pub async fn resource_names(
	ctx: &WorkspaceContext,
	resource_ids: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, String>, AppError> {
	let mut resources = BTreeMap::from([(ctx.workspace_id, "workspace".to_string())]);

	let resource_ids = resource_ids
		.into_iter()
		.filter(|resource_id| *resource_id != ctx.workspace_id)
		.collect::<BTreeSet<_>>();

	if resource_ids.is_empty() {
		return Ok(resources);
	}

	let response = make_request(
		ApiRequest::<GetResourcesInfoRequest>::builder()
			.path(GetResourcesInfoPath {
				workspace_id: ctx.workspace_id,
			})
			.headers(GetResourcesInfoRequestHeaders {
				authorization: ctx.actor.token().clone(),
				user_agent: constants::USER_AGENT,
			})
			.body(GetResourcesInfoRequest { resource_ids })
			.build(),
	)
	.await?
	.body;

	for WithId { id, data } in response.resources.into_iter().flatten() {
		let ResourceInfo {
			name,
			resource_type,
		} = data;

		resources.insert(
			id,
			match resource_type {
				ResourceType::Workspace => "workspace".to_string(),
				resource_type => format!(
					"{} {}",
					resource_type_name(resource_type),
					name.unwrap_or_else(|| id.to_string())
				),
			},
		);
	}

	Ok(resources)
}

/// What a resource is printed as in a binding, from the names
/// [`resource_names`] got
pub fn resource_text(resource_id: Uuid, resources: &BTreeMap<Uuid, String>) -> String {
	resources
		.get(&resource_id)
		.cloned()
		.unwrap_or_else(|| format!("resource ID `{resource_id}`"))
}

/// What a binding is printed as, such as `Editor on deployment web`, from the
/// names [`role_names`] and [`resource_names`] got
pub fn binding_text(
	binding: &RoleBindingGrant,
	roles: &BTreeMap<Uuid, String>,
	resources: &BTreeMap<Uuid, String>,
) -> String {
	let RoleBindingGrant {
		role_id,
		resource_id,
	} = binding;

	format!(
		"{} on {}",
		roles
			.get(role_id)
			.cloned()
			.unwrap_or_else(|| format!("role ID `{role_id}`")),
		resource_text(*resource_id, resources)
	)
}
