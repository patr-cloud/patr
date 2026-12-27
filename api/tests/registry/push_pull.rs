use std::collections::BTreeMap;

use api::routes::registry_patr_cloud::handlers::{blob::*, manifest::*};
use headers::Header;
use http::HeaderValue;
use models::{
	ApiSuccessResponseBody,
	api::workspace::container_registry::*,
	rbac::WorkspacePermission,
	utils::Range,
};
use oci_spec::image::MediaType;

use super::helpers::*;
use crate::prelude::*;

#[tokio::test]
async fn push_image_shows_in_api_manifests() {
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

	// Check via API that the manifest appears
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

	assert!(
		!response.response.manifests.is_empty(),
		"expected at least one manifest after push"
	);

	let manifest = response
		.response
		.manifests
		.iter()
		.find(|m| m.digest == image.manifest_digest);
	assert!(
		manifest.is_some(),
		"pushed manifest digest {} not found in API list",
		image.manifest_digest
	);
}

/// A malformed range (end before start) is ignored and the whole blob is
/// served, whatever the S3 store would have answered for it.
#[tokio::test]
async fn get_blob_ignores_malformed_range() {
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
		.make_registry_call(RegistryUnprocessedApiRequest::<GetBlobPath> {
			path: GetBlobPath {
				workspace_id: workspace.id,
				repo_name: repo.name.clone(),
				digest: image.layer_digest.clone(),
			},
			query: (),
			headers: GetBlobRequestHeaders {
				authorization: BearerToken::from_str(&api_token.token).unwrap(),
				range: OptionalHeader::new(Some(
					Range::decode(&mut std::iter::once(&HeaderValue::from_static(
						"bytes=500-0",
					)))
					.unwrap(),
				)),
			},
			body: Body::empty(),
		})
		.await;

	assert_eq!(StatusCode::OK, response.status_code());
	assert_eq!(image.layer_bytes, response.into_bytes().to_vec());
}

#[tokio::test]
async fn push_tag_shows_in_api_tags() {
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

	// Check via API that the tag appears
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

	let tag = response.response.tags.iter().find(|t| t.tag == "v1");
	assert!(tag.is_some(), "pushed tag 'v1' not found in API tag list");

	let tag = tag.unwrap();
	assert_eq!(
		tag.digest, image.manifest_digest,
		"tag digest does not match pushed manifest digest"
	);
}

#[tokio::test]
async fn push_tag_updates_existing() {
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

	// Push first image with tag "v1" (seed 0)
	let image1 = setup
		.push_test_image(&api_token.token, &workspace.id, &repo.name, "v1")
		.await;

	// Push a different image with the same tag "v1" (seed 42)
	let image2 = {
		let img = build_minimal_oci_image(42);
		setup
			.push_blob(
				&api_token.token,
				&workspace.id,
				&repo.name,
				&img.config_digest,
				&img.config_bytes,
			)
			.await;
		setup
			.push_blob(
				&api_token.token,
				&workspace.id,
				&repo.name,
				&img.layer_digest,
				&img.layer_bytes,
			)
			.await;
		let response = setup
			.push_manifest(
				&api_token.token,
				&workspace.id,
				&repo.name,
				"v1",
				&img.manifest_bytes,
			)
			.await;
		assert_eq!(
			response.status_code(),
			StatusCode::CREATED,
			"manifest push failed: {}",
			std::str::from_utf8(&response.into_bytes()).unwrap_or("<non-utf8>")
		);
		img
	};

	// The two images must have different digests
	assert_ne!(
		image1.manifest_digest, image2.manifest_digest,
		"images with different seeds must produce different digests"
	);

	// Verify the tag now points to the second image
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

	let v1_tags: Vec<_> = response
		.response
		.tags
		.iter()
		.filter(|t| t.tag == "v1")
		.collect();

	assert_eq!(v1_tags.len(), 1, "expected exactly one 'v1' tag");
	assert_eq!(
		v1_tags[0].digest, image2.manifest_digest,
		"tag should point to the latest pushed image"
	);
}

#[tokio::test]
async fn delete_manifest_removes_from_list() {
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

	// Delete via API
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

	// Verify manifest is gone from list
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

	let found = response
		.response
		.manifests
		.iter()
		.any(|m| m.digest == image.manifest_digest);
	assert!(!found, "manifest should be gone after deletion");
}

#[tokio::test]
async fn delete_manifest_with_tag_removes_both() {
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

	// Delete manifest via API (by digest)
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

	// Verify tag is also gone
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

	let tag = response.response.tags.iter().find(|t| t.tag == "v1");
	assert!(
		tag.is_none(),
		"tag 'v1' should be removed after manifest deletion"
	);
}

#[tokio::test]
async fn registry_delete_manifest_returns_405() {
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

	// Try to DELETE via registry endpoint — should be 405
	let response = setup
		.make_registry_call(RegistryUnprocessedApiRequest::<DeleteManifestPath> {
			path: DeleteManifestPath {
				workspace_id: workspace.id,
				repo_name: repo.name.clone(),
				reference: image.manifest_digest.clone(),
			},
			query: (),
			headers: DeleteManifestRequestHeaders {
				authorization: BearerToken::from_str(&api_token.token).unwrap(),
			},
			body: Body::empty(),
		})
		.await;

	assert_eq!(
		response.status_code(),
		StatusCode::METHOD_NOT_ALLOWED,
		"registry DELETE manifest should return 405, got {}",
		response.status_code()
	);
}

/// Two repositories in one workspace and a third in another, with a token for
/// each workspace.
struct ThreeRepos {
	/// Holds the image that the other two repositories don't have.
	owner: RepoAccess,
	/// In the same workspace as `owner`, with the same token.
	sibling: RepoAccess,
	/// In another user's workspace.
	stranger: RepoAccess,
}

/// Where a repository is, and a token that can push to it and pull from it.
struct RepoAccess {
	token: String,
	workspace_id: Uuid,
	repo_id: Uuid,
	repo_name: String,
}

impl ThreeRepos {
	async fn create(setup: &TestSetup) -> Self {
		let mut repos = Vec::new();
		for repo_count in [2, 1] {
			let user = setup.create_test_user().await;
			let workspace = setup.create_test_workspace(&user.access_token).await;
			let token = setup
				.create_test_api_token(
					&user.access_token,
					BTreeMap::from([(workspace.id, WorkspacePermission::SuperAdmin)]),
				)
				.await;
			for _ in 0..repo_count {
				let repo = setup
					.create_test_container_repo(&user.access_token, workspace.id)
					.await;
				repos.push(RepoAccess {
					token: token.token.clone(),
					workspace_id: workspace.id,
					repo_id: repo.id,
					repo_name: repo.name,
				});
			}
		}
		let [owner, sibling, stranger] = repos.try_into().ok().unwrap();
		Self {
			owner,
			sibling,
			stranger,
		}
	}
}

impl RepoAccess {
	async fn push_image(&self, setup: &TestSetup, tag: &str) -> TestOciImage {
		setup
			.push_test_image(&self.token, &self.workspace_id, &self.repo_name, tag)
			.await
	}

	async fn push_blob(&self, setup: &TestSetup, data: &[u8]) -> String {
		let digest = sha256_digest(data);
		setup
			.push_blob(
				&self.token,
				&self.workspace_id,
				&self.repo_name,
				&digest,
				data,
			)
			.await;
		digest
	}

	/// Push a manifest and return the response's status and body.
	async fn push_manifest(
		&self,
		setup: &TestSetup,
		media_type: MediaType,
		manifest: &[u8],
	) -> (StatusCode, String) {
		let response = setup
			.push_manifest_of_type(
				&self.token,
				&self.workspace_id,
				&self.repo_name,
				"pushed",
				media_type,
				manifest,
			)
			.await;
		(
			response.status_code(),
			String::from_utf8_lossy(&response.into_bytes()).into_owned(),
		)
	}

	async fn get_blob(&self, setup: &TestSetup, digest: &str) -> StatusCode {
		setup
			.make_registry_call(RegistryUnprocessedApiRequest::<GetBlobPath> {
				path: GetBlobPath {
					workspace_id: self.workspace_id,
					repo_name: self.repo_name.clone(),
					digest: digest.to_string(),
				},
				query: (),
				headers: GetBlobRequestHeaders {
					authorization: BearerToken::from_str(&self.token).unwrap(),
					range: OptionalHeader::new(None),
				},
				body: Body::empty(),
			})
			.await
			.status_code()
	}
}

/// An image manifest, or an artifact manifest if `artifact_type` is set.
fn manifest_naming(artifact_type: Option<&str>, config: &str, layers: &[&str]) -> Vec<u8> {
	let mut manifest = serde_json::json!({
		"schemaVersion": 2,
		"mediaType": MediaType::ImageManifest.to_string(),
		"config": {
			"mediaType": MediaType::ImageConfig.to_string(),
			"digest": config,
			"size": 1,
		},
		"layers": layers
			.iter()
			.map(|digest| {
				serde_json::json!({
					"mediaType": MediaType::ImageLayerGzip.to_string(),
					"digest": digest,
					"size": 1,
				})
			})
			.collect::<Vec<_>>(),
	});
	if let Some(artifact_type) = artifact_type {
		manifest["artifactType"] = artifact_type.into();
	}
	serde_json::to_vec(&manifest).unwrap()
}

/// Blobs are shared by the whole registry, but a manifest can only name the ones
/// its own repository has. Otherwise naming one would be enough to pull it.
#[tokio::test]
async fn manifest_cannot_name_a_blob_its_repository_does_not_have() {
	let setup = setup().await.expect("failed to setup test server");
	let repos = ThreeRepos::create(&setup).await;
	let image = repos.owner.push_image(&setup, "v1").await;

	for repo in [&repos.sibling, &repos.stranger] {
		// Something the repository does have, unique to it
		let own_image = build_unique_oci_image(repo.repo_name.as_bytes());
		let own_config = repo.push_blob(&setup, &own_image.config_bytes).await;
		let unknown = sha256_digest(repo.repo_id.to_string().as_bytes());

		let push = async |manifest: Vec<u8>| {
			repo.push_manifest(&setup, MediaType::ImageManifest, &manifest)
				.await
		};
		let artifact = Some("application/vnd.example.test");
		let refused = push(manifest_naming(artifact, &own_config, &[&unknown])).await;
		assert_eq!(StatusCode::NOT_FOUND, refused.0);

		for (name, manifest) in [
			(
				"artifact config",
				manifest_naming(artifact, &image.layer_digest, &[]),
			),
			(
				"artifact layer",
				manifest_naming(artifact, &own_config, &[&image.layer_digest]),
			),
			(
				"image config",
				manifest_naming(None, &image.config_digest, &[]),
			),
			(
				"image layer",
				manifest_naming(None, &own_config, &[&image.layer_digest]),
			),
			("the image's own manifest", image.manifest_bytes.clone()),
		] {
			assert_eq!(
				refused,
				push(manifest).await,
				"{name}: should be refused just like a blob that doesn't exist"
			);
		}

		for digest in [&image.layer_digest, &image.config_digest] {
			assert_eq!(StatusCode::NOT_FOUND, repo.get_blob(&setup, digest).await);
		}

		// Uploading the blobs is what makes them the repository's
		repo.push_blob(&setup, &image.config_bytes).await;
		repo.push_blob(&setup, &image.layer_bytes).await;
		assert_eq!(
			StatusCode::CREATED,
			push(image.manifest_bytes.clone()).await.0
		);
		assert_eq!(
			StatusCode::OK,
			repo.get_blob(&setup, &image.layer_digest).await
		);
	}
}

/// Like blobs, the images in an index have to be in the index's repository.
#[tokio::test]
async fn index_cannot_name_an_image_its_repository_does_not_have() {
	let setup = setup().await.expect("failed to setup test server");
	let repos = ThreeRepos::create(&setup).await;
	let image = repos.owner.push_image(&setup, "v1").await;
	let index = build_oci_index(&[&image]);

	for repo in [&repos.sibling, &repos.stranger] {
		let own_image = repo.push_image(&setup, "v1").await;
		let unknown = build_unique_oci_image(repo.repo_id.to_string().as_bytes());

		let push = async |index: &[u8]| {
			repo.push_manifest(&setup, MediaType::ImageIndex, index)
				.await
		};
		let refused = push(&build_oci_index(&[&own_image, &unknown])).await;
		assert_eq!(StatusCode::NOT_FOUND, refused.0);
		assert_eq!(refused, push(&index).await);
		assert_eq!(refused, push(&build_oci_index(&[&own_image, &image])).await);
		assert_eq!(
			StatusCode::CREATED,
			push(&build_oci_index(&[&own_image])).await.0
		);
	}

	// Still refused once the index itself is in the registry
	assert_eq!(
		StatusCode::CREATED,
		repos
			.owner
			.push_manifest(&setup, MediaType::ImageIndex, &index)
			.await
			.0
	);
	assert_eq!(
		StatusCode::NOT_FOUND,
		repos
			.stranger
			.push_manifest(&setup, MediaType::ImageIndex, &index)
			.await
			.0
	);
}

/// A manifest that is an index and an image at once would have its references
/// checked as one and be read as the other, so it's refused under either content
/// type.
#[tokio::test]
async fn manifest_cannot_be_both_an_index_and_an_image() {
	let setup = setup().await.expect("failed to setup test server");
	let repos = ThreeRepos::create(&setup).await;
	let repo = &repos.stranger;

	let image = repos.owner.push_image(&setup, "v1").await;

	let mut manifest = serde_json::from_slice::<serde_json::Value>(&manifest_naming(
		None,
		&image.config_digest,
		&[],
	))
	.unwrap();
	manifest["manifests"] = serde_json::json!([]);
	// Unique content, since manifests are shared by the whole registry
	manifest["annotations"] = serde_json::json!({ "repo": repo.repo_name });
	let manifest = serde_json::to_vec(&manifest).unwrap();

	for media_type in [MediaType::ImageIndex, MediaType::ImageManifest] {
		assert_eq!(
			StatusCode::BAD_REQUEST,
			repo.push_manifest(&setup, media_type, &manifest).await.0
		);
	}
}

/// An upload counts for its repository until it expires, however many manifests
/// name it. Clients push the images of a multi-arch build in parallel and upload
/// a layer they share only once, so a push can't use up the upload.
#[tokio::test]
async fn upload_outlives_the_manifest_that_names_it() {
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

	// With its only manifest gone, just the uploads tie the blobs to the repository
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
	assert_eq!(StatusCode::ACCEPTED, response.status_code());

	let response = setup
		.push_manifest(
			&api_token.token,
			&workspace.id,
			&repo.name,
			"v2",
			&image.manifest_bytes,
		)
		.await;
	assert_eq!(StatusCode::CREATED, response.status_code());
}
