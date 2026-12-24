use std::{collections::HashMap, str::FromStr};

use axum::http::StatusCode;
use models::{api::workspace::*, prelude::*, rbac::ResourceType};

use crate::prelude::*;

/// The handler to resolve a batch of resource IDs into their names and resource
/// types. Resource names are not stored centrally — each resource type keeps
/// its name in its own table — so this joins the central `resource` table
/// against every type table and coalesces the name. A managed URL has no name
/// column, so its name is the URL it serves: its host, followed by its path
/// unless the path is `/`.
///
/// A name is only given to someone who can view what it names: a resource of
/// a type that has a `view` permission needs that permission on it, a role
/// needs `ViewRoles` on the workspace, and the workspace itself is named for
/// any of its members. Each type's table is joined through
/// `RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID` with that type's permission, which
/// is only run for the types that were asked about.
///
/// The response contains one entry per requested ID. IDs that don't resolve to
/// a live resource in this workspace (deleted, or belonging to another
/// workspace) come back as `None` entries, and so do a resource the caller
/// can't view and one whose type has no table to take a name from.
pub async fn get_resources_info(
	AuthenticatedAppRequest {
		request:
			ProcessedApiRequest {
				path: GetResourcesInfoPath { workspace_id },
				query: (),
				headers:
					GetResourcesInfoRequestHeaders {
						authorization: _,
						user_agent: _,
					},
				body: GetResourcesInfoRequestProcessed { resource_ids },
			},
		database,
		redis: _,
		client_ip: _,
		actor_data,
		state: _,
	}: AuthenticatedAppRequest<'_, GetResourcesInfoRequest>,
) -> Result<AppResponse<GetResourcesInfoRequest>, ErrorType> {
	info!(
		"Resolving {} resource ID(s) in workspace `{workspace_id}`",
		resource_ids.len()
	);

	let ids = resource_ids.iter().copied().collect::<Vec<_>>();

	let resolved = query!(
		r#"
		SELECT
			resource.id,
			resource_type.name AS "resource_type!",
			COALESCE(
				deployment.name::TEXT,
				container_registry_repository.name,
				secret.name::TEXT,
				workspace_domain.name || '.' || workspace_domain.tld,
				runner.name,
				service_account.name,
				workspace.name::TEXT,
				role.name,
				CASE managed_url.sub_domain
					WHEN '@' THEN ''
					ELSE managed_url.sub_domain || '.'
				END ||
				managed_url_domain.name || '.' || managed_url_domain.tld ||
				CASE managed_url.path
					WHEN '/' THEN ''
					ELSE managed_url.path
				END
			) AS "name?"
		FROM
			resource
		INNER JOIN
			resource_type
			ON resource_type.id = resource.resource_type_id
		LEFT JOIN
			deployment
			ON
				deployment.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $4)
				)
		LEFT JOIN
			container_registry_repository
			ON
				container_registry_repository.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $5)
				)
		LEFT JOIN
			secret
			ON
				secret.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $6)
				)
		LEFT JOIN
			workspace_domain
			ON
				workspace_domain.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $7)
				)
		LEFT JOIN
			runner
			ON
				runner.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $8)
				)
		LEFT JOIN
			service_account
			ON
				service_account.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $9)
				)
		LEFT JOIN
			workspace
			ON workspace.id = resource.id
		LEFT JOIN
			role
			ON
				role.id = resource.id AND
				resource.workspace_id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $10)
				)
		LEFT JOIN
			managed_url
			ON
				managed_url.id = resource.id AND
				resource.id IN (
					SELECT id FROM RESOURCES_WITH_PERMISSION_FOR_LOGIN_ID($3, $11)
				)
		LEFT JOIN
			workspace_domain AS managed_url_domain
			ON managed_url_domain.id = managed_url.domain_id
		WHERE
			resource.workspace_id = $1 AND
			resource.id = ANY($2::UUID[]) AND
			resource.deleted IS NULL;
		"#,
		workspace_id,
		ids as _,
		actor_data.login_id,
		Permission::Deployment(DeploymentPermission::View) as _,
		Permission::ContainerRegistryRepository(ContainerRegistryRepositoryPermission::View) as _,
		Permission::Secret(SecretPermission::View) as _,
		Permission::Domain(DomainPermission::View) as _,
		Permission::Runner(RunnerPermission::View) as _,
		Permission::ServiceAccount(ServiceAccountPermission::View) as _,
		Permission::ViewRoles as _,
		Permission::ManagedURL(ManagedURLPermission::View) as _,
	)
	.fetch_all(&mut **database)
	.await?
	.into_iter()
	.filter_map(|row| {
		let resource_type = ResourceType::from_str(&row.resource_type).ok()?;
		Some((row.id, (row.name?, resource_type)))
	})
	.collect::<HashMap<Uuid, (String, ResourceType)>>();

	let resources = resource_ids
		.into_iter()
		.map(|id| {
			resolved.get(&id).cloned().map(|(name, resource_type)| {
				WithId::new(
					id,
					ResourceInfo {
						name,
						resource_type,
					},
				)
			})
		})
		.collect();

	AppResponse::builder()
		.body(GetResourcesInfoResponse { resources })
		.headers(())
		.status_code(StatusCode::OK)
		.build()
		.into_result()
}
