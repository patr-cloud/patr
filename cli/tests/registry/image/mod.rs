//! Tests for the `patr registry image` commands.

pub mod delete;
pub mod info;
pub mod list;

use super::*;

/// The digest of the image the tests work on.
const DIGEST: &str = "sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// An image of one platform with the given digest and tags.
fn manifest(digest: &str, tags: &[&str]) -> ContainerRepositoryManifestInfo {
	ContainerRepositoryManifestInfo {
		digest: digest.to_string(),
		size: 5 * 1024 * 1024,
		kind: ManifestKind::Image,
		platforms: vec![Platform {
			os: "linux".to_string(),
			architecture: "arm64".to_string(),
			variant: None,
			os_version: None,
		}],
		artifact_type: None,
		created: OffsetDateTime::UNIX_EPOCH,
		tags: tags.iter().map(|tag| tag.to_string()).collect(),
	}
}
