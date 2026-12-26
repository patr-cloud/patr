use std::sync::LazyLock;

/// Lazily initialised HTTP client reused across GitHub API calls. GitHub
/// requires a `User-Agent` header on every request.
pub static GITHUB_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
	reqwest::Client::builder()
		.user_agent("patr-api/1.0")
		.build()
		.expect("failed to build GitHub HTTP client")
});
