use std::collections::BTreeSet;

use models::{
	ApiSuccessResponseBody,
	api::workspace::{managed_url::*, rbac::user::RoleBindingGrant, *},
	prelude::*,
	rbac::ResourceType,
	utils::{BearerToken, Uuid},
};

use crate::prelude::*;

/// Resolve a batch of resource IDs in a workspace, returning the response body.
async fn resolve(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	resource_ids: impl IntoIterator<Item = Uuid>,
) -> GetResourcesInfoResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<GetResourcesInfoRequest>::builder()
				.path(GetResourcesInfoPath { workspace_id })
				.headers(GetResourcesInfoRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(GetResourcesInfoRequest {
					resource_ids: resource_ids.into_iter().collect::<BTreeSet<_>>(),
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetResourcesInfoResponse>>()
		.response
}

#[tokio::test]
async fn resolves_name_and_type() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let response = resolve(&setup, &user.access_token, workspace.id, [runner.id]).await;

	assert_eq!(1, response.resources.len());
	let resolved = response.resources[0].as_ref().expect("runner not resolved");
	assert_eq!(runner.id, resolved.id);
	assert_eq!(runner.name, resolved.name);
	assert_eq!(ResourceType::Runner, resolved.resource_type);
}

#[tokio::test]
async fn container_repo_resolves() {
	// Exercises a second COALESCE branch: `container_registry_repository.name` is
	// a plain TEXT column, where `runner.name` and most others are CITEXT cast to
	// TEXT. If the casts in the query were wrong, only one of these would work.
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = resolve(&setup, &user.access_token, workspace.id, [repo.id]).await;

	assert_eq!(1, response.resources.len());
	let resolved = response.resources[0].as_ref().expect("repo not resolved");
	assert_eq!(repo.id, resolved.id);
	assert_eq!(repo.name, resolved.name);
	assert_eq!(
		ResourceType::ContainerRegistryRepository,
		resolved.resource_type
	);
}

#[tokio::test]
async fn service_account_resolves() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let sa = setup
		.create_test_service_account(&user.access_token, workspace.id, vec![])
		.await;

	let response = resolve(&setup, &user.access_token, workspace.id, [sa.id]).await;

	assert_eq!(1, response.resources.len());
	let resolved = response.resources[0]
		.as_ref()
		.expect("service account not resolved");
	assert_eq!(sa.id, resolved.id);
	assert_eq!(sa.name, resolved.name);
	assert_eq!(ResourceType::ServiceAccount, resolved.resource_type);
}

/// Create a redirect managed URL on the given sub-domain and path, returning
/// its ID.
async fn create_managed_url(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	domain_id: Uuid,
	sub_domain: &str,
	path: &str,
) -> Uuid {
	setup
		.make_web_dashboard_call(
			ApiRequest::<CreateManagedURLRequest>::builder()
				.path(CreateManagedURLPath { workspace_id })
				.headers(CreateManagedURLRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateManagedURLRequest {
					sub_domain: sub_domain.to_string(),
					domain_id,
					path: path.to_string(),
					url_type: ManagedUrlType::Redirect {
						url: "https://example.com".to_string(),
						permanent_redirect: false,
						http_only: false,
					},
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateManagedURLResponse>>()
		.response
		.id
		.id
}

#[tokio::test]
async fn workspace_and_role_resolve() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let role = setup
		.create_test_role(&user.access_token, workspace.id)
		.await;

	let response = resolve(
		&setup,
		&user.access_token,
		workspace.id,
		[workspace.id, role.id],
	)
	.await;

	assert_eq!(2, response.resources.len());

	let resolved_workspace = response
		.resources
		.iter()
		.flatten()
		.find(|resource| resource.id == workspace.id)
		.expect("workspace not resolved");
	assert_eq!(workspace.name, resolved_workspace.name);
	assert_eq!(ResourceType::Workspace, resolved_workspace.resource_type);

	let resolved_role = response
		.resources
		.iter()
		.flatten()
		.find(|resource| resource.id == role.id)
		.expect("role not resolved");
	assert_eq!(role.name, resolved_role.name);
	assert_eq!(ResourceType::Role, resolved_role.resource_type);
}

#[tokio::test]
async fn managed_url_resolves_to_the_url_it_serves() {
	// A managed URL has no name column, so its name is its host followed by its
	// path. The apex sub-domain `@` and the root path `/` are both left out.
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let domain = setup
		.create_test_domain(&user.access_token, workspace.id)
		.await;
	setup.mark_test_domain_verified(domain.id).await;

	for (sub_domain, path, name) in [
		("app", "/api", format!("app.{}/api", domain.domain)),
		("www", "/", format!("www.{}", domain.domain)),
		("@", "/docs", format!("{}/docs", domain.domain)),
		("@", "/", domain.domain.clone()),
	] {
		let managed_url_id = create_managed_url(
			&setup,
			&user.access_token,
			workspace.id,
			domain.id,
			sub_domain,
			path,
		)
		.await;

		let response = resolve(&setup, &user.access_token, workspace.id, [managed_url_id]).await;

		assert_eq!(1, response.resources.len());
		let resolved = response.resources[0]
			.as_ref()
			.expect("managed URL not resolved");
		assert_eq!(managed_url_id, resolved.id);
		assert_eq!(name, resolved.name);
		assert_eq!(ResourceType::ManagedURL, resolved.resource_type);
	}
}

#[tokio::test]
async fn unresolved_id_returns_none() {
	// The frontend renders one row per requested ID and falls back to showing the
	// raw ID when it cannot be resolved, so an unknown ID must come back as a
	// `None` entry rather than being dropped from the response.
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let unknown = Uuid::new_v4();
	let response = resolve(&setup, &user.access_token, workspace.id, [unknown]).await;

	assert_eq!(1, response.resources.len());
	assert!(response.resources[0].is_none());
}

#[tokio::test]
async fn one_entry_per_requested_id() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let unknown = Uuid::new_v4();

	let response = resolve(
		&setup,
		&user.access_token,
		workspace.id,
		[runner.id, repo.id, unknown],
	)
	.await;

	assert_eq!(3, response.resources.len());

	let resolved_runner = response
		.resources
		.iter()
		.flatten()
		.find(|resource| resource.id == runner.id)
		.expect("runner missing from response");
	assert_eq!(ResourceType::Runner, resolved_runner.resource_type);

	let resolved_repo = response
		.resources
		.iter()
		.flatten()
		.find(|resource| resource.id == repo.id)
		.expect("repo missing from response");
	assert_eq!(
		ResourceType::ContainerRegistryRepository,
		resolved_repo.resource_type
	);

	// The unknown ID resolves to nothing, so exactly one slot comes back `None`.
	assert_eq!(1, response.resources.iter().filter(|r| r.is_none()).count());
}

#[tokio::test]
async fn other_workspace_resource_is_null() {
	// The query is scoped by `resource.workspace_id`. Without that, this endpoint
	// would leak resource names across workspace boundaries to any member.
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;

	let runner_in_b = setup
		.create_test_runner(&user.access_token, workspace_b.id)
		.await;

	let response = resolve(&setup, &user.access_token, workspace_a.id, [runner_in_b.id]).await;

	assert_eq!(1, response.resources.len());
	assert!(response.resources[0].is_none());
}

#[tokio::test]
async fn empty_request_returns_empty_response() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = resolve(&setup, &user.access_token, workspace.id, []).await;

	assert!(response.resources.is_empty());
}

#[tokio::test]
async fn duplicate_ids_collapse() {
	// `resource_ids` is a BTreeSet, so the same ID sent twice yields one entry.
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let response = resolve(
		&setup,
		&user.access_token,
		workspace.id,
		[runner.id, runner.id],
	)
	.await;

	assert_eq!(1, response.resources.len());
}

#[tokio::test]
async fn non_member_cannot_resolve() {
	// The endpoint is behind WorkspaceMembershipAuthenticator.
	let setup = setup().await.expect("failed to setup test server");
	let owner = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&owner.access_token).await;
	let runner = setup
		.create_test_runner(&owner.access_token, workspace.id)
		.await;

	let outsider = setup.create_test_user().await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetResourcesInfoRequest>::builder()
				.path(GetResourcesInfoPath {
					workspace_id: workspace.id,
				})
				.headers(GetResourcesInfoRequestHeaders {
					authorization: outsider.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(GetResourcesInfoRequest {
					resource_ids: BTreeSet::from([runner.id]),
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}

/// The name each of the IDs resolved to, in the order they were asked for,
/// with `None` for one that wasn't named.
async fn names(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	resource_ids: &[Uuid],
) -> Vec<Option<String>> {
	let response = resolve(setup, token, workspace_id, resource_ids.iter().copied()).await;

	resource_ids
		.iter()
		.map(|id| {
			response
				.resources
				.iter()
				.flatten()
				.find(|resource| resource.id == *id)
				.map(|resource| resource.name.clone())
		})
		.collect()
}

#[tokio::test]
async fn only_what_the_caller_can_view_is_named() {
	let setup = setup().await.expect("failed to setup test server");
	let owner = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&owner.access_token).await;
	let runner = setup
		.create_test_runner(&owner.access_token, workspace.id)
		.await;
	let granted = setup
		.create_test_deployment(&owner.access_token, workspace.id, runner.id)
		.await;
	let other = setup
		.create_test_deployment(&owner.access_token, workspace.id, runner.id)
		.await;
	let role = setup
		.create_role_with_permissions(
			&owner.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::Deployment(DeploymentPermission::View))],
		)
		.await;

	// The role is granted on one deployment alone, so the member can view
	// neither the other deployment, nor the runner, nor the roles.
	let member = setup
		.add_user_to_workspace_with_grants(
			&owner.access_token,
			workspace.id,
			vec![RoleBindingGrant {
				role_id: role.id,
				resource_id: granted.id,
			}],
		)
		.await;

	let ids = [granted.id, other.id, runner.id, role.id, workspace.id];

	assert_eq!(
		vec![
			Some(granted.name.clone()),
			None,
			None,
			None,
			Some(workspace.name.clone()),
		],
		names(&setup, &member.access_token, workspace.id, &ids).await,
	);

	// The owner still gets every one of them.
	assert_eq!(
		vec![
			Some(granted.name),
			Some(other.name),
			Some(runner.name),
			Some(role.name),
			Some(workspace.name),
		],
		names(&setup, &owner.access_token, workspace.id, &ids).await,
	);
}

#[tokio::test]
async fn a_grant_on_the_workspace_names_every_resource_of_that_type() {
	let setup = setup().await.expect("failed to setup test server");
	let owner = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&owner.access_token).await;
	let runner = setup
		.create_test_runner(&owner.access_token, workspace.id)
		.await;
	let first = setup
		.create_test_deployment(&owner.access_token, workspace.id, runner.id)
		.await;
	let second = setup
		.create_test_deployment(&owner.access_token, workspace.id, runner.id)
		.await;
	let role = setup
		.create_role_with_permissions(
			&owner.access_token,
			workspace.id,
			vec![setup.get_permission_id(Permission::Deployment(DeploymentPermission::View))],
		)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&owner.access_token, workspace.id, role.id)
		.await;

	// Viewing deployments says nothing of runners, whatever the grant is on.
	assert_eq!(
		vec![Some(first.name), Some(second.name), None],
		names(
			&setup,
			&member.access_token,
			workspace.id,
			&[first.id, second.id, runner.id]
		)
		.await,
	);
}

#[tokio::test]
async fn a_role_is_named_for_whoever_can_view_roles() {
	let setup = setup().await.expect("failed to setup test server");
	let owner = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&owner.access_token).await;
	let runner = setup
		.create_test_runner(&owner.access_token, workspace.id)
		.await;

	// `create_test_role` makes a role that holds `ViewRoles`.
	let role = setup
		.create_test_role(&owner.access_token, workspace.id)
		.await;
	let member = setup
		.add_user_to_workspace_with_role(&owner.access_token, workspace.id, role.id)
		.await;

	assert_eq!(
		vec![Some(role.name), None],
		names(
			&setup,
			&member.access_token,
			workspace.id,
			&[role.id, runner.id]
		)
		.await,
	);
}
