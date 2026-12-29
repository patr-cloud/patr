use comfy_table::Table;
use models::api::workspace::container_registry::*;

use crate::prelude::*;

/// Print info about an image (manifest) in a container registry repository
#[derive(Command)]
pub struct ImageInfo {
	/// The repository the image is in
	#[tui(search = ContainerRepository, short = 'r', alias = "repo")]
	pub repository: Uuid,
	/// The digest or tag of the image to print info about
	#[tui(search = ContainerRepositoryManifestInfo, scope = repository, positional)]
	pub digest: String,
}

impl Command for ImageInfo {
	type Context = WorkspaceContext;
	type Output = Output<GetContainerRepositoryManifestDetailsResponse>;

	async fn execute(self, ctx: &Self::Context) -> Result<Self::Output, AppError> {
		let Self {
			repository: repository_id,
			digest: digest_or_tag,
		} = self;

		let response = make_request(
			&ctx.instance,
			ApiRequest::<GetContainerRepositoryManifestDetailsRequest>::builder()
				.path(GetContainerRepositoryManifestDetailsPath {
					workspace_id: ctx.workspace_id,
					repository_id,
					digest_or_tag,
				})
				.headers(GetContainerRepositoryManifestDetailsRequestHeaders {
					authorization: ctx.actor.token().clone(),
					user_agent: constants::USER_AGENT,
				})
				.build(),
		)
		.await?
		.body;

		let manifest = &response.manifest_details;

		let mut table = Table::new();
		table.add_row(["Digest".to_string(), manifest.digest.clone()]);
		table.add_row(["Kind".to_string(), manifest.kind.to_string()]);
		table.add_row(["Platform".to_string(), manifest.platform_label()]);
		table.add_row(["Size".to_string(), format_size(manifest.size)]);
		table.add_row(["Tags".to_string(), manifest.tags.join(", ")]);
		table.add_row(["Created".to_string(), manifest.created.to_string()]);

		let mut text = table.to_string();

		if !response.referenced_manifests.is_empty() {
			text.push_str("\n\nImages:\n");
			text.push_str(
				&Table::new()
					.set_header(["Digest", "Size", "Platform"])
					.add_rows(response.referenced_manifests.iter().map(|manifest| {
						[
							manifest.digest.clone(),
							format_size(manifest.size),
							manifest.platform_label(),
						]
					}))
					.to_string(),
			);
		}

		if !response.layers.is_empty() {
			text.push_str("\n\nLayers:\n");
			text.push_str(
				&Table::new()
					.set_header(["Digest", "Size", "Media Type"])
					.add_rows(response.layers.iter().map(|layer| {
						[
							layer.digest.clone(),
							format_size(layer.size),
							layer.media_type.clone(),
						]
					}))
					.to_string(),
			);
		}

		Ok(Output {
			text,
			json: response,
		})
	}
}
