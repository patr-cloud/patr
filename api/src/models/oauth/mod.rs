/// The claims carried by the tokens this provider issues.
pub mod claims;
/// The identity claims a grant's scopes let a client see.
pub mod identity;
/// The keys that sign those tokens.
pub mod keys;

use crate::utils::config::AppConfig;

/// The identity scopes this provider issues. They gate what `/userinfo` and
/// the id token disclose, not what the access token can do.
pub const SUPPORTED_SCOPES: [&str; 4] = ["openid", "profile", "email", "offline_access"];

/// The OIDC issuer, and the audience of the access tokens the API accepts.
/// Cloud serves the API on its own subdomain; self-hosted under `/api`.
pub fn issuer(config: &AppConfig) -> String {
	let base_domain = &config.server.base_domain;
	if cfg!(feature = "cloud") {
		format!("https://api.{base_domain}")
	} else {
		format!("https://{base_domain}/api")
	}
}
