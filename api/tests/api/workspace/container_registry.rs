use std::collections::BTreeMap;

use models::{
	ApiSuccessResponseBody,
	api::workspace::{container_registry::*, deployment::*},
	rbac::WorkspacePermission,
	utils::{ListResourceQuery, Uuid},
};

use crate::{
	prelude::*,
	registry::helpers::{TestOciImage, build_minimal_oci_image_with_ports, build_unique_oci_image},
};

#[tokio::test]
async fn create_repository_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	assert!(!repo.name.is_empty());
}

#[tokio::test]
async fn create_repository_duplicate() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateContainerRepositoryRequest>::builder()
				.path(CreateContainerRepositoryPath {
					workspace_id: workspace.id,
				})
				.headers(CreateContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateContainerRepositoryRequest {
					name: repo.name.clone(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"expected client error for duplicate repository name"
	);
}

#[tokio::test]
async fn list_repositories_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let _repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoriesResponse>>();

	assert_eq!(1, response.response.repositories.len());
}

#[tokio::test]
async fn list_repositories_empty() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoriesResponse>>();

	assert!(response.response.repositories.is_empty());
}

#[tokio::test]
async fn get_repository_info_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
				.path(GetContainerRepositoryInfoPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(GetContainerRepositoryInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetContainerRepositoryInfoResponse>>();

	assert_eq!(repo.name, response.response.repository.name);
}

#[tokio::test]
async fn get_repository_info_nonexistent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
				.path(GetContainerRepositoryInfoPath {
					workspace_id: workspace.id,
					repository_id: Uuid::nil(),
				})
				.headers(GetContainerRepositoryInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}

#[tokio::test]
async fn delete_repository_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryRequest>::builder()
				.path(DeleteContainerRepositoryPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(DeleteContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			DeleteContainerRepositoryResponse,
		));

	// Verify it's gone
	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
				.path(GetContainerRepositoryInfoPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(GetContainerRepositoryInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}

#[tokio::test]
async fn list_manifests_empty() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
				.path(ListContainerRepositoryManifestsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(ListContainerRepositoryManifestsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoryManifestsResponse>>();

	assert!(response.response.manifests.is_empty());
}

/// page/count slice the manifest list, pages don't overlap, and every page
/// reports the full total.
#[tokio::test]
async fn list_manifests_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	for i in 0..5 {
		let image = build_unique_oci_image(format!("{}-{i}", repo.name).as_bytes());
		setup
			.push_blob(
				&api_token.token,
				&workspace.id,
				&repo.name,
				&image.config_digest,
				&image.config_bytes,
			)
			.await;
		setup
			.push_blob(
				&api_token.token,
				&workspace.id,
				&repo.name,
				&image.layer_digest,
				&image.layer_bytes,
			)
			.await;
		setup
			.push_manifest(
				&api_token.token,
				&workspace.id,
				&repo.name,
				&format!("v{i}"),
				&image.manifest_bytes,
			)
			.await;
	}

	let mut pages = Vec::new();
	for page in 0..3usize {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
					.path(ListContainerRepositoryManifestsPath {
						workspace_id: workspace.id,
						repository_id: repo.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: None,
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListContainerRepositoryManifestsRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		assert_eq!("5", response.header("x-total-count"));
		pages.push(
			response.json::<ApiSuccessResponseBody<ListContainerRepositoryManifestsResponse>>(),
		);
	}
	assert_eq!(2, pages[0].response.manifests.len());
	assert_eq!(2, pages[1].response.manifests.len());
	assert_eq!(1, pages[2].response.manifests.len());
	let digests = pages
		.iter()
		.flat_map(|page| page.response.manifests.iter().map(|m| m.digest.clone()))
		.collect::<std::collections::BTreeSet<_>>();
	assert_eq!(
		5,
		digests.len(),
		"the three pages should cover 5 distinct manifests"
	);
}

/// An image is left out of the list only when an index in the same repository
/// names it, since that index's row stands in for it. Manifests are shared by
/// the whole registry, so an index in another repository names the same image
/// but has no row in this list.
#[tokio::test]
async fn list_manifests_hides_an_image_only_under_its_own_index() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let sibling_repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let other_user = setup.create_test_user().await;
	let other_workspace = setup.create_test_workspace(&other_user.access_token).await;
	let other_repo = setup
		.create_test_container_repo(&other_user.access_token, other_workspace.id)
		.await;
	let other_api_token = setup
		.create_test_api_token(
			&other_user.access_token,
			BTreeMap::from([(other_workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	let listed = || async {
		setup
			.make_web_dashboard_call(
				ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
					.path(ListContainerRepositoryManifestsPath {
						workspace_id: workspace.id,
						repository_id: repo.id,
					})
					.headers(ListContainerRepositoryManifestsRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await
			.json::<ApiSuccessResponseBody<ListContainerRepositoryManifestsResponse>>()
			.response
			.manifests
			.into_iter()
			.map(|manifest| manifest.digest)
			.collect::<Vec<_>>()
	};

	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;
	assert_eq!(vec![image.manifest_digest.clone()], listed().await);

	// An index can only name images in its own repository, so the other two
	// repositories need the image as well.
	setup
		.push_oci_image(
			&api_token.token,
			&workspace.id,
			&sibling_repo.name,
			"v1",
			&image,
		)
		.await;
	setup
		.push_oci_image(
			&other_api_token.token,
			&other_workspace.id,
			&other_repo.name,
			"v1",
			&image,
		)
		.await;

	setup
		.push_test_index(
			&api_token.token,
			&workspace.id,
			&sibling_repo.name,
			"multi",
			&[&image],
		)
		.await;
	assert_eq!(
		vec![image.manifest_digest.clone()],
		listed().await,
		"an index in another repository of the workspace shouldn't hide the image"
	);

	setup
		.push_test_index(
			&other_api_token.token,
			&other_workspace.id,
			&other_repo.name,
			"multi",
			&[&image],
		)
		.await;
	assert_eq!(
		vec![image.manifest_digest.clone()],
		listed().await,
		"an index in another workspace shouldn't hide the image"
	);

	let index_digest = setup
		.push_test_index(
			&api_token.token,
			&workspace.id,
			&repo.name,
			"multi",
			&[&image],
		)
		.await;
	assert_eq!(
		vec![index_digest],
		listed().await,
		"an index in the same repository should stand in for the image"
	);
}

/// A non-zero page past the end of the manifest list is rejected as out of
/// bounds.
#[tokio::test]
async fn list_manifests_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v0")
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
				.path(ListContainerRepositoryManifestsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 10,
					page: 50,
					additional_query: (),
				})
				.headers(ListContainerRepositoryManifestsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(
		400,
		response.status_code().as_u16(),
		"a page past the end should be PageOutOfBounds (400)"
	);
}

#[tokio::test]
async fn list_tags_empty() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryTagsRequest>::builder()
				.path(ListContainerRepositoryTagsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(ListContainerRepositoryTagsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoryTagsResponse>>();

	assert!(response.response.tags.is_empty());
}

/// page/count slice the tag list, pages don't overlap, and every page reports
/// the full total.
#[tokio::test]
async fn list_tags_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v0")
		.await;
	for i in 1..5 {
		setup
			.push_manifest(
				&api_token.token,
				&workspace.id,
				&repo.name,
				&format!("v{i}"),
				&image.manifest_bytes,
			)
			.await;
	}

	let mut pages = Vec::new();
	for page in 0..3usize {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListContainerRepositoryTagsRequest>::builder()
					.path(ListContainerRepositoryTagsPath {
						workspace_id: workspace.id,
						repository_id: repo.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: None,
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListContainerRepositoryTagsRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		assert_eq!("5", response.header("x-total-count"));
		pages.push(response.json::<ApiSuccessResponseBody<ListContainerRepositoryTagsResponse>>());
	}
	assert_eq!(2, pages[0].response.tags.len());
	assert_eq!(2, pages[1].response.tags.len());
	assert_eq!(1, pages[2].response.tags.len());
	let tags = pages
		.iter()
		.flat_map(|page| page.response.tags.iter().map(|t| t.tag.clone()))
		.collect::<std::collections::BTreeSet<_>>();
	assert_eq!(
		5,
		tags.len(),
		"the three pages should cover 5 distinct tags"
	);
}

/// A non-zero page past the end of the tag list is rejected as out of bounds.
#[tokio::test]
async fn list_tags_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v0")
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryTagsRequest>::builder()
				.path(ListContainerRepositoryTagsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 10,
					page: 50,
					additional_query: (),
				})
				.headers(ListContainerRepositoryTagsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(
		400,
		response.status_code().as_u16(),
		"a page past the end should be PageOutOfBounds (400)"
	);
}

#[tokio::test]
async fn create_repository_invalid_name() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateContainerRepositoryRequest>::builder()
				.path(CreateContainerRepositoryPath {
					workspace_id: workspace.id,
				})
				.headers(CreateContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateContainerRepositoryRequest {
					name: "!!!".to_string(),
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"repository name failing RESOURCE_NAME_REGEX should be rejected"
	);
}

#[tokio::test]
async fn delete_repository_in_use_by_deployment() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;

	let machine_type = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id;

	// Create a deployment that points at the patr-registry repo.
	let _ = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: random_name(8),
					registry: DeploymentRegistry::PatrRegistry {
						registry: PatrRegistry,
						repository_id: repo.id,
					},
					image_tag: "latest".to_string(),
					runner: runner.id,
					machine_type,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports: BTreeMap::new(),
						environment_variables: BTreeMap::new(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>();

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryRequest>::builder()
				.path(DeleteContainerRepositoryPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(DeleteContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"deleting a repository referenced by a deployment should fail with ResourceInUse"
	);
}

#[tokio::test]
async fn container_registry_cross_workspace() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace_a.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryInfoRequest>::builder()
				.path(GetContainerRepositoryInfoPath {
					workspace_id: workspace_b.id,
					repository_id: repo.id,
				})
				.headers(GetContainerRepositoryInfoRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"repository in workspace A should not be reachable via workspace B's path"
	);
}

#[tokio::test]
async fn get_manifest_details_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryManifestDetailsRequest>::builder()
				.path(GetContainerRepositoryManifestDetailsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: image.manifest_digest.clone(),
				})
				.headers(GetContainerRepositoryManifestDetailsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetContainerRepositoryManifestDetailsResponse>>();

	assert_eq!(
		image.manifest_digest,
		response.response.manifest_details.digest
	);
	assert!(
		response
			.response
			.manifest_details
			.tags
			.iter()
			.any(|t| t == "v1")
	);
}

#[tokio::test]
async fn get_manifest_details_nonexistent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryManifestDetailsRequest>::builder()
				.path(GetContainerRepositoryManifestDetailsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag:
						"sha256:0000000000000000000000000000000000000000000000000000000000000000"
							.to_string(),
				})
				.headers(GetContainerRepositoryManifestDetailsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"unknown manifest digest should return 4xx"
	);
}

#[tokio::test]
async fn delete_manifest_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryManifestRequest>::builder()
				.path(DeleteContainerRepositoryManifestPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: image.manifest_digest.clone(),
				})
				.headers(DeleteContainerRepositoryManifestRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			DeleteContainerRepositoryManifestResponse,
		));

	let manifests = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
				.path(ListContainerRepositoryManifestsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(ListContainerRepositoryManifestsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoryManifestsResponse>>();

	assert!(
		manifests.response.manifests.is_empty(),
		"manifest should be gone after delete"
	);
}

/// Deleting by a tag deletes the manifest that tag points at.
#[tokio::test]
async fn delete_manifest_by_tag_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryManifestRequest>::builder()
				.path(DeleteContainerRepositoryManifestPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: "v1".to_string(),
				})
				.headers(DeleteContainerRepositoryManifestRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			DeleteContainerRepositoryManifestResponse,
		));

	let manifests = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
				.path(ListContainerRepositoryManifestsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(ListContainerRepositoryManifestsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoryManifestsResponse>>();

	assert!(
		manifests.response.manifests.is_empty(),
		"manifest should be gone after deleting it by tag"
	);
}

#[tokio::test]
async fn delete_manifest_nonexistent() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryManifestRequest>::builder()
				.path(DeleteContainerRepositoryManifestPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag:
						"sha256:0000000000000000000000000000000000000000000000000000000000000000"
							.to_string(),
				})
				.headers(DeleteContainerRepositoryManifestRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"deleting an unknown manifest should return 4xx"
	);
}

#[tokio::test]
async fn get_exposed_ports_no_ports() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryExposedPortsRequest>::builder()
				.path(GetContainerRepositoryExposedPortsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: "v1".to_string(),
				})
				.headers(GetContainerRepositoryExposedPortsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetContainerRepositoryExposedPortsResponse>>();

	assert!(
		response.response.ports.is_empty(),
		"image with no ExposedPorts in config should return empty list"
	);
}

#[tokio::test]
async fn get_exposed_ports_works() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;

	// Custom push: image config declares 8080/tcp.
	let image = build_minimal_oci_image_with_ports(0, &[8080]);
	setup
		.push_blob(
			&api_token.token,
			&workspace.id,
			&repo.name,
			&image.config_digest,
			&image.config_bytes,
		)
		.await;
	setup
		.push_blob(
			&api_token.token,
			&workspace.id,
			&repo.name,
			&image.layer_digest,
			&image.layer_bytes,
		)
		.await;
	let push_resp = setup
		.push_manifest(
			&api_token.token,
			&workspace.id,
			&repo.name,
			"v1",
			&image.manifest_bytes,
		)
		.await;
	assert_eq!(push_resp.status_code(), StatusCode::CREATED);

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<GetContainerRepositoryExposedPortsRequest>::builder()
				.path(GetContainerRepositoryExposedPortsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: "v1".to_string(),
				})
				.headers(GetContainerRepositoryExposedPortsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<GetContainerRepositoryExposedPortsResponse>>();

	assert_eq!(
		response.response.ports,
		vec![8080],
		"image with ExposedPorts: 8080/tcp should return [8080]"
	);
}

#[tokio::test]
async fn delete_manifest_in_use_by_deployment() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;

	let machine_type = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id;

	let _ = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: random_name(8),
					registry: DeploymentRegistry::PatrRegistry {
						registry: PatrRegistry,
						repository_id: repo.id,
					},
					image_tag: "v1".to_string(),
					runner: runner.id,
					machine_type,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports: BTreeMap::new(),
						environment_variables: BTreeMap::new(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>();

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryManifestRequest>::builder()
				.path(DeleteContainerRepositoryManifestPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: image.manifest_digest.clone(),
				})
				.headers(DeleteContainerRepositoryManifestRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(
		response.status_code().is_client_error(),
		"deleting a manifest used by a live deployment should fail with ResourceInUse"
	);
}

/// A manifest is in use when a deployment runs any of its tags, not just the
/// tag named in the delete.
#[tokio::test]
async fn delete_manifest_in_use_through_sibling_tag() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let runner = setup
		.create_test_runner(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	// The test image is seeded by repo name, so both tags point at the same
	// manifest.
	let image = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;
	let sibling = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "latest")
		.await;
	assert_eq!(image.manifest_digest, sibling.manifest_digest);

	let machine_type = setup
		.make_web_dashboard_call(
			ApiRequest::<ListAllDeploymentMachineTypeRequest>::builder()
				.path(ListAllDeploymentMachineTypePath {
					workspace_id: workspace.id,
				})
				.headers(ListAllDeploymentMachineTypeRequestHeaders {
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListAllDeploymentMachineTypeResponse>>()
		.response
		.machine_types[0]
		.id;

	let _ = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateDeploymentRequest>::builder()
				.path(CreateDeploymentPath {
					workspace_id: workspace.id,
				})
				.headers(CreateDeploymentRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateDeploymentRequest {
					name: random_name(8),
					registry: DeploymentRegistry::PatrRegistry {
						registry: PatrRegistry,
						repository_id: repo.id,
					},
					image_tag: "latest".to_string(),
					runner: runner.id,
					machine_type,
					running_details: DeploymentRunningDetails {
						deploy_on_push: false,
						min_horizontal_scale: 1,
						max_horizontal_scale: 1,
						ports: BTreeMap::new(),
						environment_variables: BTreeMap::new(),
						startup_probe: None,
						liveness_probe: None,
						config_mounts: BTreeMap::new(),
						volumes: BTreeMap::new(),
					},
					deploy_on_create: false,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<CreateDeploymentResponse>>();

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryManifestRequest>::builder()
				.path(DeleteContainerRepositoryManifestPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
					digest_or_tag: "v1".to_string(),
				})
				.headers(DeleteContainerRepositoryManifestRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(
		422,
		response.status_code().as_u16(),
		"deleting v1 while a deployment runs latest on the same manifest should be ResourceInUse"
	);
}

/// A duplicate name is rejected with 409, but the name becomes available again
/// once the repo is deleted.
#[tokio::test]
async fn create_repository_reusable_after_delete() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let dup = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateContainerRepositoryRequest>::builder()
				.path(CreateContainerRepositoryPath {
					workspace_id: workspace.id,
				})
				.headers(CreateContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateContainerRepositoryRequest {
					name: repo.name.clone(),
				})
				.build(),
		)
		.await;
	assert_eq!(
		409,
		dup.status_code().as_u16(),
		"duplicate repo name should be ResourceAlreadyExists (409)"
	);

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryRequest>::builder()
				.path(DeleteContainerRepositoryPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(DeleteContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			DeleteContainerRepositoryResponse,
		));

	let recreate = setup
		.make_web_dashboard_call(
			ApiRequest::<CreateContainerRepositoryRequest>::builder()
				.path(CreateContainerRepositoryPath {
					workspace_id: workspace.id,
				})
				.headers(CreateContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.body(CreateContainerRepositoryRequest {
					name: repo.name.clone(),
				})
				.build(),
		)
		.await;
	assert!(
		recreate.status_code().is_success(),
		"the name should be reusable after delete, got {}",
		recreate.status_code()
	);
}

/// The same repository name is allowed in two different workspaces.
#[tokio::test]
async fn create_repository_same_name_across_workspaces() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	let name = random_name(8);

	for ws in [workspace_a.id, workspace_b.id] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<CreateContainerRepositoryRequest>::builder()
					.path(CreateContainerRepositoryPath { workspace_id: ws })
					.headers(CreateContainerRepositoryRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.body(CreateContainerRepositoryRequest { name: name.clone() })
					.build(),
			)
			.await;
		assert!(
			response.status_code().is_success(),
			"same name should be allowed in each workspace, got {}",
			response.status_code()
		);
	}
}

/// Deleting an already-deleted repo hits the soft-deleted resource and is
/// denied by the authorizer (401, same as a never-created id — no existence
/// leak).
#[tokio::test]
async fn delete_repository_already_deleted() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryRequest>::builder()
				.path(DeleteContainerRepositoryPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(DeleteContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.assert_json(&ApiSuccessResponseBody::new(
			DeleteContainerRepositoryResponse,
		));

	let second = setup
		.make_web_dashboard_call(
			ApiRequest::<DeleteContainerRepositoryRequest>::builder()
				.path(DeleteContainerRepositoryPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.headers(DeleteContainerRepositoryRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;
	assert_eq!(
		401,
		second.status_code().as_u16(),
		"deleting an already-deleted repo should 401 (anti-enumeration)"
	);
}

/// The list is ordered by created ascending (oldest first).
#[tokio::test]
async fn list_repositories_ordered_created_asc() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let mut names = Vec::new();
	for _ in 0..3 {
		let repo = setup
			.create_test_container_repo(&user.access_token, workspace.id)
			.await;
		names.push(repo.name);
	}

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 100,
					page: 0,
					additional_query: (),
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
		.json::<ApiSuccessResponseBody<ListContainerRepositoriesResponse>>();

	let listed: Vec<String> = response
		.response
		.repositories
		.iter()
		.map(|r| r.name.clone())
		.collect();
	assert_eq!(names, listed, "repositories should be ordered created ASC");
}

/// page/count slice the repository list and pages don't overlap.
#[tokio::test]
async fn list_repositories_pagination() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	for _ in 0..5 {
		setup
			.create_test_container_repo(&user.access_token, workspace.id)
			.await;
	}

	let mut pages = Vec::new();
	for page in 0..3usize {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListContainerRepositoriesRequest>::builder()
					.path(ListContainerRepositoriesPath {
						workspace_id: workspace.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: None,
						count: 2,
						page,
						additional_query: (),
					})
					.headers(ListContainerRepositoriesRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;
		assert_eq!("5", response.header("x-total-count"));
		pages.push(response.json::<ApiSuccessResponseBody<ListContainerRepositoriesResponse>>());
	}
	let page0 = &pages[0];
	let page1 = &pages[1];
	let page2 = &pages[2];
	assert_eq!(2, page0.response.repositories.len());
	assert_eq!(2, page1.response.repositories.len());
	assert_eq!(1, page2.response.repositories.len());

	let ids: std::collections::BTreeSet<Uuid> = page0
		.response
		.repositories
		.iter()
		.chain(page1.response.repositories.iter())
		.chain(page2.response.repositories.iter())
		.map(|r| r.id)
		.collect();
	assert_eq!(
		5,
		ids.len(),
		"the three pages should cover 5 distinct repos"
	);
}

/// A non-zero page past the end of the result set is rejected as out of bounds
/// (PageOutOfBounds → 400) rather than returning an empty page.
#[tokio::test]
async fn list_repositories_page_out_of_bounds() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: None,
					count: 10,
					page: 9,
					additional_query: (),
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(
		400,
		response.status_code().as_u16(),
		"a page past the end should be PageOutOfBounds (400)"
	);
}

/// The total count only covers the repositories that match the search.
#[tokio::test]
async fn list_repositories_search_counts_only_matches() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo1 = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: ContainerRepositorySearchParams {
						name: Some(repo1.name.clone()),
						..Default::default()
					},
					q: None,
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!("1", response.header("x-total-count"));
	let body = response.json::<ApiSuccessResponseBody<ListContainerRepositoriesResponse>>();
	assert_eq!(1, body.response.repositories.len());
	assert_eq!(repo1.id, body.response.repositories[0].id);
}

/// `q` matches a repository by name, and the total count only covers the
/// matches.
#[tokio::test]
async fn list_repositories_q_counts_only_matches() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo1 = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q: Some(repo1.name.to_uppercase()),
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!("1", response.header("x-total-count"));
	let body = response.json::<ApiSuccessResponseBody<ListContainerRepositoriesResponse>>();
	assert_eq!(1, body.response.repositories.len());
	assert_eq!(repo1.id, body.response.repositories[0].id);
}

/// Pushes an image built from `seed` to a repository under `tag`.
async fn push_unique_image(
	setup: &TestSetup,
	api_token: &str,
	workspace_id: &Uuid,
	repo_name: &str,
	seed: &str,
	tag: &str,
) -> TestOciImage {
	let image = build_unique_oci_image(seed.as_bytes());
	setup
		.push_blob(
			api_token,
			workspace_id,
			repo_name,
			&image.config_digest,
			&image.config_bytes,
		)
		.await;
	setup
		.push_blob(
			api_token,
			workspace_id,
			repo_name,
			&image.layer_digest,
			&image.layer_bytes,
		)
		.await;
	setup
		.push_manifest(
			api_token,
			workspace_id,
			repo_name,
			tag,
			&image.manifest_bytes,
		)
		.await;
	image
}

/// `q` matches a tag by its name or by its manifest's digest, and the total
/// count only covers the matches.
#[tokio::test]
async fn list_tags_q_matches_name_or_digest() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	push_unique_image(
		&setup,
		&api_token.token,
		&workspace.id,
		&repo.name,
		&format!("{}-alpha", repo.name),
		"alpha",
	)
	.await;
	let beta = push_unique_image(
		&setup,
		&api_token.token,
		&workspace.id,
		&repo.name,
		&format!("{}-beta", repo.name),
		"beta",
	)
	.await;

	for (q, expected_tag) in [
		("ALP".to_string(), "alpha"),
		(beta.manifest_digest[7..27].to_string(), "beta"),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListContainerRepositoryTagsRequest>::builder()
					.path(ListContainerRepositoryTagsPath {
						workspace_id: workspace.id,
						repository_id: repo.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: Some(q),
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListContainerRepositoryTagsRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!("1", response.header("x-total-count"));
		let body = response.json::<ApiSuccessResponseBody<ListContainerRepositoryTagsResponse>>();
		assert_eq!(1, body.response.tags.len());
		assert_eq!(expected_tag, body.response.tags[0].tag);
	}
}

/// `q` matches a manifest by its digest or by one of its tags, and the total
/// count only covers the matches.
#[tokio::test]
async fn list_manifests_q_matches_digest_or_tag() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let alpha = push_unique_image(
		&setup,
		&api_token.token,
		&workspace.id,
		&repo.name,
		&format!("{}-alpha", repo.name),
		"alpha",
	)
	.await;
	let beta = push_unique_image(
		&setup,
		&api_token.token,
		&workspace.id,
		&repo.name,
		&format!("{}-beta", repo.name),
		"beta",
	)
	.await;

	for (q, expected_digest) in [
		("ALP".to_string(), alpha.manifest_digest.clone()),
		(
			beta.manifest_digest[7..27].to_string(),
			beta.manifest_digest.clone(),
		),
	] {
		let response = setup
			.make_web_dashboard_call(
				ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
					.path(ListContainerRepositoryManifestsPath {
						workspace_id: workspace.id,
						repository_id: repo.id,
					})
					.query(ListResourceQuery {
						sort: None,
						search: Default::default(),
						q: Some(q),
						count: 10,
						page: 0,
						additional_query: (),
					})
					.headers(ListContainerRepositoryManifestsRequestHeaders {
						authorization: user.access_token.clone(),
						user_agent: TEST_USER_AGENT,
					})
					.build(),
			)
			.await;

		assert_eq!("1", response.header("x-total-count"));
		let body =
			response.json::<ApiSuccessResponseBody<ListContainerRepositoryManifestsResponse>>();
		assert_eq!(1, body.response.manifests.len());
		assert_eq!(expected_digest, body.response.manifests[0].digest);
	}
}

/// A tag filter with a NUL byte is rejected (400) rather than failing in the
/// database: list-of-strings filters get the same checks as text filters.
#[tokio::test]
async fn list_manifests_tag_filter_with_nul_is_rejected() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;
	let repo = setup
		.create_test_container_repo(&user.access_token, workspace.id)
		.await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryManifestsRequest>::builder()
				.path(ListContainerRepositoryManifestsPath {
					workspace_id: workspace.id,
					repository_id: repo.id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: ContainerRepositoryManifestInfoSearchParams {
						tags: Some(vec!["latest".to_string(), "a\0b".to_string()]),
						..Default::default()
					},
					q: None,
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListContainerRepositoryManifestsRequestHeaders {
					authorization: user.access_token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert_eq!(400, response.status_code().as_u16());
}

/// Lists a repository's tags with `q`, under the given workspace's path.
async fn list_tags_with_q(
	setup: &TestSetup,
	token: &BearerToken,
	workspace_id: Uuid,
	repository_id: Uuid,
	q: Option<String>,
) -> axum_test::TestResponse {
	setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoryTagsRequest>::builder()
				.path(ListContainerRepositoryTagsPath {
					workspace_id,
					repository_id,
				})
				.query(ListResourceQuery {
					sort: None,
					search: Default::default(),
					q,
					count: 10,
					page: 0,
					additional_query: (),
				})
				.headers(ListContainerRepositoryTagsRequestHeaders {
					authorization: token.clone(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await
}

/// A `q` matching only a tag in another workspace finds nothing in this
/// workspace's repository, and doesn't count it.
#[tokio::test]
async fn list_tags_q_excludes_other_workspace() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	let repo_a = setup
		.create_test_container_repo(&user.access_token, workspace_a.id)
		.await;
	let repo_b = setup
		.create_test_container_repo(&user.access_token, workspace_b.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([
				(workspace_a.id, WorkspacePermission::SuperAdmin),
				(workspace_b.id, WorkspacePermission::SuperAdmin),
			]),
		)
		.await;
	push_unique_image(
		&setup,
		&api_token.token,
		&workspace_a.id,
		&repo_a.name,
		&format!("{}-a", repo_a.name),
		"latest",
	)
	.await;
	let tag_b = random_name(8);
	let image_b = push_unique_image(
		&setup,
		&api_token.token,
		&workspace_b.id,
		&repo_b.name,
		&format!("{}-b", repo_b.name),
		&tag_b,
	)
	.await;

	for q in [tag_b.clone(), image_b.manifest_digest[7..27].to_string()] {
		let response = list_tags_with_q(
			&setup,
			&user.access_token,
			workspace_a.id,
			repo_a.id,
			Some(q.clone()),
		)
		.await;

		assert_eq!("0", response.header("x-total-count"), "q = {q}");
		let body = response.json::<ApiSuccessResponseBody<ListContainerRepositoryTagsResponse>>();
		assert!(body.response.tags.is_empty(), "q = {q}");
	}

	let response = list_tags_with_q(
		&setup,
		&user.access_token,
		workspace_b.id,
		repo_b.id,
		Some(tag_b.clone()),
	)
	.await;
	assert_eq!(
		"1",
		response.header("x-total-count"),
		"q should find the tag in its own workspace"
	);
}

/// Another workspace's repository can't be listed under this workspace's
/// path, even by a caller who is super admin of both, with or without `q`.
#[tokio::test]
async fn list_tags_of_other_workspace_repository_denied() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace_a = setup.create_test_workspace(&user.access_token).await;
	let workspace_b = setup.create_test_workspace(&user.access_token).await;
	let repo_b = setup
		.create_test_container_repo(&user.access_token, workspace_b.id)
		.await;
	let api_token = setup
		.create_test_api_token(
			&user.access_token,
			BTreeMap::from([(workspace_b.id, WorkspacePermission::SuperAdmin)]),
		)
		.await;
	let tag_b = random_name(8);
	push_unique_image(
		&setup,
		&api_token.token,
		&workspace_b.id,
		&repo_b.name,
		&format!("{}-b", repo_b.name),
		&tag_b,
	)
	.await;

	for q in [None, Some(tag_b.clone())] {
		let response = list_tags_with_q(
			&setup,
			&user.access_token,
			workspace_a.id,
			repo_b.id,
			q.clone(),
		)
		.await;

		assert_eq!(401, response.status_code().as_u16(), "q = {q:?}");
	}
}

#[tokio::test]
async fn container_registry_unauthorized() {
	let setup = setup().await.expect("failed to setup test server");
	let user = setup.create_test_user().await;
	let workspace = setup.create_test_workspace(&user.access_token).await;

	let response = setup
		.make_web_dashboard_call(
			ApiRequest::<ListContainerRepositoriesRequest>::builder()
				.path(ListContainerRepositoriesPath {
					workspace_id: workspace.id,
				})
				.headers(ListContainerRepositoriesRequestHeaders {
					authorization: BearerToken::from_str("invalid-token").unwrap(),
					user_agent: TEST_USER_AGENT,
				})
				.build(),
		)
		.await;

	assert!(response.status_code().is_client_error());
}
