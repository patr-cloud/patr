//! `patr registry usage`.

use super::*;

#[tokio::test]
async fn prints_what_the_registry_holds() {
	let ids = Ids::new();
	let server = setup::reset().await;

	Mock::given(method("GET"))
		.and(path(format!(
			"/workspace/{}/container-registry/usage",
			ids.workspace
		)))
		.respond_with(setup::success(GetContainerRegistryUsageResponse {
			used_bytes: 3 * 1024 * 1024 * 1024,
			repository_count: 7,
			image_count: 42,
		}))
		.mount(server)
		.await;

	let output = setup::run(setup::state(ids.workspace), &["registry", "usage"])
		.await
		.expect("registry usage failed");

	for (label, value) in [
		("Storage Used", "3.00 GiB"),
		("Repositories", "7"),
		("Images", "42"),
	] {
		let row = output
			.text
			.lines()
			.find(|line| line.contains(label))
			.unwrap_or_else(|| panic!("no row for `{label}` in:\n{}", output.text));

		assert!(row.contains(value), "{row}");
	}
	assert_eq!(output.json["usedBytes"], 3221225472u64);
}
