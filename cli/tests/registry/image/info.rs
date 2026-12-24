//! `patr registry image info`.

use super::*;

/// A tag or a digest is what the API takes, so what is given goes into the
/// request as it is, without being looked up first.
#[tokio::test]
async fn prints_the_image_given_by_tag() {
	let ids = Ids::new();
	let server = setup::reset().await;
	let route = format!("{}/manifest/v1", ids.route());

	mount_repository(server, &ids).await;
	Mock::given(method("GET"))
		.and(path(route.as_str()))
		.respond_with(setup::success(
			GetContainerRepositoryManifestDetailsResponse {
				manifest_details: manifest(DIGEST, &["v1", "latest"]),
				referenced_manifests: vec![],
				layers: vec![ContainerRepositoryManifestLayer {
					digest: format!("sha256:{:064x}", 1),
					size: 2 * 1024 * 1024,
					media_type: "application/vnd.oci.image.layer.v1.tar+gzip".to_string(),
				}],
			},
		))
		.mount(server)
		.await;

	let output = setup::run(
		setup::state(ids.workspace),
		&["registry", "image", "info", "-r", REPOSITORY_NAME, "v1"],
	)
	.await
	.expect("image info failed");

	assert_eq!(
		setup::routes(server).await,
		[
			format!("GET /workspace/{}/container-registry", ids.workspace),
			format!("GET {route}"),
		]
	);
	for shown in [
		DIGEST,
		"linux/arm64",
		"5.00 MiB",
		"v1, latest",
		"Layers:",
		"2.00 MiB",
		"application/vnd.oci.image.layer.v1.tar+gzip",
	] {
		assert!(output.text.contains(shown), "{}", output.text);
	}
	assert!(!output.text.contains("Images:"), "{}", output.text);
	assert_eq!(output.json["digest"], DIGEST);
}
