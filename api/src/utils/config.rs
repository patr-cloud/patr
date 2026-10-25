use std::{
	collections::BTreeMap,
	env,
	fmt::{Display, Formatter},
	fs,
	net::SocketAddr,
	path::{Path, PathBuf},
};

use config::{Case, Config, Environment, File};
use models::api::SignUpMode;
use serde::{Deserialize, Serialize};

/// Parses the configuration of the application and returns the parsed config.
/// In case of any errors while parsing, this function will panic.
///
/// This should ideally be only called once during initialization and the parsed
/// config should be used for the lifetime of the application.
pub fn parse_config() -> AppConfig {
	let env = if cfg!(debug_assertions) {
		"dev".to_string()
	} else {
		env::var("PATR_ENV").unwrap_or_else(|_| "prod".into())
	};

	match env.as_ref() {
		"prod" | "production" => Config::builder()
			.add_source(File::with_name("config").required(false))
			.set_default("environment", "production")
			.expect("unable to set environment to production"),
		"dev" | "development" => Config::builder()
			.add_source(File::with_name("./config/api").required(false))
			.add_source(File::with_name("../config/api").required(false))
			.set_default("environment", "development")
			.expect("unable to set environment to development"),
		_ => {
			panic!("Unknown running environment found!");
		}
	}
	// Env-var keys use `__` as the nested-key separator and `_` as the word
	// boundary inside each segment; `convert_case(Camel)` then matches the
	// `#[serde(rename_all = "camelCase")]` field names. E.g.
	// PATR__DATABASE__CONNECTION_LIMIT → database.connectionLimit.
	.add_source(
		Environment::with_prefix("PATR")
			.separator("__")
			.convert_case(Case::Camel),
	)
	.build()
	.expect("unable to merge with environment variables")
	.try_deserialize()
	.expect("unable to parse settings")
}

/// The global application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
	/// HTTP server binding configuration
	pub server: ServerConfig,
	/// The pepper used to hash passwords
	pub password_pepper: String,
	/// The secret used to sign JWTs
	pub jwt_secret: String,
	/// This is the primary domain that all deployments and all user-facing URLs
	/// will be hosted on
	#[cfg(feature = "cloud")]
	pub primary_hosted_domain: String,
	/// The environment the application is running in. This is set at runtime
	/// based on an environment variable and if the application is compiled with
	/// debug mode.
	pub environment: RunningEnvironment,
	/// The configuration for sending emails via SMTP
	pub email: EmailConfig,
	/// The configuration for S3, used for storing layers of docker images
	pub s3: S3Config,
	/// The configuration for the database to connect to
	pub database: DatabaseConfig,
	/// The configuration for Redis. This is used for caching, rate limiting and
	/// for subscribing to events from the database on websockets
	pub redis: RedisConfig,
	// pub email: EmailConfig,
	/// The cloudflare settings to use for the API
	#[cfg(feature = "cloud")]
	pub cloudflare: CloudflareConfig,
	/// The opentelemetry endpoint to send traces to
	pub opentelemetry: OpenTelemetryConfig,
	/// The configuration for IpInfo to get IpAddress details
	#[cfg(feature = "cloud")]
	pub ipinfo: IpInfoConfig,
	/// The configuration for social login providers (GitHub, etc.)
	#[cfg(feature = "cloud")]
	pub social_login: SocialLoginConfig,
	/// The configuration for OpenBao, the store for resource secrets
	pub open_bao: OpenBaoConfig,
	/// Knobs for the OCI registry endpoints
	pub registry: RegistryConfig,
	/// Who may create an account. The default is `open` on cloud and
	/// `inviteOnly` on self-hosted
	#[serde(default = "default_sign_up_mode")]
	pub sign_up_mode: SignUpMode,
	/// The settings for Patr's own OAuth 2.1 / OpenID Connect provider.
	/// Defaulted because every config file written before this feature
	/// existed omits it, and the config crate treats a missing field as a
	/// hard error — without this the API refuses to boot on upgrade.
	#[serde(default)]
	pub oauth: OAuthConfig,
}

/// The default value for the sign-up mode
fn default_sign_up_mode() -> SignUpMode {
	if cfg!(feature = "cloud") {
		SignUpMode::Open
	} else {
		SignUpMode::InviteOnly
	}
}

/// OCI registry settings — currently the values surfaced in the
/// `WWW-Authenticate` Bearer challenge that docker clients use to scope
/// credentials and locate the token endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryConfig {
	/// The `service="..."` value in the Bearer challenge. Docker scopes
	/// credentials in `~/.docker/config.json` by this string.
	pub service: String,
	/// The `realm="..."` URL in the Bearer challenge. Must be reachable
	/// from the docker client (not just the API host).
	pub realm: String,
}

/// HTTP server binding configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerConfig {
	/// The address to listen on
	pub bind_address: SocketAddr,
	/// The base path of the API
	pub api_base_path: String,
	/// The canonical base domain the API is served on. In cloud, this is the
	/// root of the platform (e.g. `patr.cloud`) and sub-services live on
	/// `api.`, `app.`, `registry.` subdomains. In self-hosted, this is the
	/// single domain that path-routes everything.
	pub base_domain: String,
}

/// The configuration for social login providers
#[cfg(feature = "cloud")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SocialLoginConfig {
	/// The configuration for GitHub OAuth2 SSO
	pub github: GitHubOAuthConfig,
}

/// The environment the application is running in
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RunningEnvironment {
	/// The application is running in development mode
	Development,
	/// The application is running in production mode
	Production,
}

impl Display for RunningEnvironment {
	fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
		write!(
			formatter,
			"{}",
			match self {
				RunningEnvironment::Development => "Development",
				RunningEnvironment::Production => "Production",
			}
		)
	}
}

/// The configuration for S3, where objects and large files used by the API will
/// be stored in
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct S3Config {
	/// The endpoint of the S3 server
	pub endpoint: String,
	/// The region of the S3 server
	pub region: String,
	/// The bucket to store objects in
	pub bucket: String,
	/// The access key to use to connect to the S3 server
	pub key: String,
	/// The secret key to use to connect to the S3 server
	pub secret: String,
	/// Whether to use path-style addressing for S3 requests.
	/// Required for MinIO and other S3-compatible stores that don't support
	/// virtual-hosted-style addressing.
	#[serde(default)]
	pub force_path_style: bool,
}

/// The configuration for the database to connect to. This will be the primary
/// data store for all information contained in the API
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatabaseConfig {
	/// The host of the database
	pub host: String,
	/// The port of the database
	pub port: u16,
	/// The username to use to connect to the database
	pub user: String,
	/// The password to use to connect to the database
	pub password: String,
	/// The name of the database to connect to within the database server
	pub database: String,
	/// The maximum number of connections to the database
	pub connection_limit: u32,
}

/// The configuration for Redis. This is used for caching, rate limiting and for
/// subscribing to events from the database on websockets
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisConfig {
	/// The host of the Redis server
	pub host: String,
	/// The port of the Redis server
	pub port: u16,
	/// The username to use to connect to the Redis server, if any
	pub user: Option<String>,
	/// The password to use to connect to the Redis server, if any
	pub password: Option<String>,
	/// The database to use within the Redis server. The default is 0
	#[serde(default = "default_redis_database")]
	pub database: u8,
	/// Whether or not to use TLS to connect to the Redis server
	pub secure: bool,
}

/// The default value for the Redis database
fn default_redis_database() -> u8 {
	0
}

/// The configuration for Cloudflare to use for the API. This is used to
/// setup DNS records and for Cloudflare Tunnels.
#[cfg(feature = "cloud")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudflareConfig {
	/// The API key to use to connect to Cloudflare
	pub api_key: String,
	/// The account ID to use to connect to Cloudflare
	pub account_id: String,
	/// The namespace ID to use for Workers KV
	pub worker_namespace_id: String,
	/// The secret key to use for Cloudflare Turnstile
	pub turnstile_secret: String,
	/// The zone ID of the primary hosted zone
	pub primary_hosted_zone_id: String,
	/// The base URL for the Cloudflare API. Defaults to
	/// `https://api.cloudflare.com/client/v4` in production.
	/// Override in tests to point at a mock server.
	#[serde(default = "default_cloudflare_base_url")]
	pub base_url: String,
}

/// The default base URL for the Cloudflare API
#[cfg(feature = "cloud")]
fn default_cloudflare_base_url() -> String {
	"https://api.cloudflare.com/client/v4/".to_string()
}

/// The configuration for sending emails via SMTP
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailConfig {
	/// The SMTP server hostname
	pub host: String,
	/// The SMTP server port
	pub port: u16,
	/// Whether to connect over TLS (usually port 465). If false, the connection
	/// is upgraded with STARTTLS instead (usually port 587)
	pub secure: bool,
	/// The SMTP username for authentication
	pub username: String,
	/// The email address to use as the sender for all emails
	pub from: String,
	/// The SMTP password for authentication
	pub password: String,
}

/// The configuration for the opentelemetry endpoints
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenTelemetryConfig {
	/// The metrics configuration for the opentelemetry endpoint
	pub tracing: TracingConfig,
	/// The loki configuration to use for logs
	pub logs: LogsConfig,
	/// The mimir configuration to use for metrics
	pub metrics: MetricsConfig,
}

/// The configuration for the opentelemetry endpoint to send traces to
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TracingConfig {
	/// The endpoint to send traces to
	pub endpoint: String,
}

/// The configuration for Loki to use for logs
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogsConfig {
	/// The endpoint to send logs to
	pub endpoint: String,
}

/// The configuration for Mimir to use for metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricsConfig {
	/// The endpoint to query for metrics
	pub endpoint: String,
	/// The username to use to connect to the Mimir server
	pub username: String,
	/// The password to use to connect to the Mimir server
	pub password: String,
}

/// The configuration for IpInfo to get information about an IP Address
#[cfg(feature = "cloud")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IpInfoConfig {
	/// The token for connecting to ipinfo.io
	pub token: String,
}

/// The configuration for OpenBao, the store for resource secrets (deployment
/// environment-variable secrets, etc.). OpenBao holds the secret values; Patr's
/// database stores only references. The API authenticates to OpenBao with
/// [`token`](Self::token).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenBaoConfig {
	/// The base URL of the OpenBao server (e.g. `http://secrets:8200`)
	pub endpoint: String,
	/// The API token used to authenticate the API with OpenBao
	pub token: String,
}

/// The configuration for GitHub OAuth2, used to allow users to sign in with
/// their GitHub account.
///
/// The GitHub OAuth App's registered Authorization callback URL should be
/// the site root (`https://app.patr.cloud/`) — the only common parent of
/// the two callback URLs below. GitHub allows any `redirect_uri` that is a
/// subpath of the registered URL.
#[cfg(feature = "cloud")]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubOAuthConfig {
	/// The Client ID of the GitHub OAuth App registered at
	/// https://github.com/settings/developers
	pub client_id: String,
	/// The Client Secret of the GitHub OAuth App
	pub client_secret: String,
	/// Frontend page that GitHub redirects to after the unauthenticated
	/// sign-in flow. In production: `https://app.patr.cloud/login/github`.
	pub callback_url: String,
	/// Frontend page that GitHub redirects to after the authenticated
	/// "Connect GitHub" flow from Profile → Connected Accounts.
	/// In production: `https://app.patr.cloud/profile/github/callback`.
	pub connect_callback_url: String,
}

/// Patr's own OAuth 2.1 / OpenID Connect provider. Clients are declared here,
/// not registered at runtime.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OAuthConfig {
	/// Keyed by `client_id`. Config file only: the env source can't express
	/// the lists, and camel-cases key segments so `patr-cli` can't be written.
	pub clients: BTreeMap<String, OAuthClientConfig>,
	/// PKCS#8 PEM files holding the ES256 keys that sign tokens. The first
	/// signs; all are published. Generate one with `openssl ecparam -name
	/// prime256v1 -genkey -noout | openssl pkcs8 -topk8 -nocrypt`.
	#[serde(deserialize_with = "read_signing_keys")]
	pub signing_keys: Vec<String>,
}

/// Reads the PEMs while the config is parsed, so a bad path fails the boot. A
/// relative path falls back to `../`, like the config file itself.
fn read_signing_keys<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
	D: serde::Deserializer<'de>,
{
	Vec::<PathBuf>::deserialize(deserializer)?
		.into_iter()
		.map(|path| {
			fs::read_to_string(&path)
				.or_else(|err| {
					if path.is_relative() {
						fs::read_to_string(Path::new("..").join(&path))
					} else {
						Err(err)
					}
				})
				.map_err(|err| {
					serde::de::Error::custom(format!(
						"could not read the OAuth signing key at `{}`: {err}",
						path.display()
					))
				})
		})
		.collect()
}

/// A single OAuth client, declared in the config.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthClientConfig {
	/// Shown on the consent screen and the authorized-apps list.
	pub name: String,
	/// Icon shown alongside the name.
	pub logo_url: String,
	/// The client's own homepage.
	pub client_uri: String,
	/// `None` for a public client, which relies on PKCE alone. The CLI is one.
	#[serde(default)]
	pub client_secret: Option<String>,
	/// Matched exactly, except loopback addresses ignore the port — a native
	/// client binds an ephemeral one (RFC 8252 section 7.3).
	pub redirect_uris: Vec<String>,
	/// Gate the claims in `/userinfo` and the id token, not what the token can
	/// do against the API.
	pub allowed_scopes: Vec<String>,
}

#[cfg(test)]
mod tests {
	use super::*;

	/// The shape an operator writes in `config/api.json`.
	#[test]
	fn clients_parse_from_a_map() {
		let config: OAuthConfig = serde_json::from_str(
			r#"{"clients":{"grafana":{"name":"Grafana","logoUrl":"https://g/logo.svg","clientUri":"https://g","clientSecret":"s","redirectUris":["https://g/cb"],"allowedScopes":["openid"]}}}"#,
		)
		.expect("a map of clients should parse");

		let client = config
			.clients
			.get("grafana")
			.expect("grafana should be present");
		assert_eq!(client.name, "Grafana");
		assert_eq!(client.client_secret.as_deref(), Some("s"));
		assert_eq!(client.redirect_uris, vec!["https://g/cb"]);
	}

	/// Every config file written before this feature existed omits the key,
	/// and the config crate treats a missing field as a hard error — so
	/// without the default the API would refuse to boot on upgrade.
	#[test]
	fn oauth_config_defaults_to_no_clients() {
		let config: OAuthConfig = serde_json::from_str("{}").expect("an empty block should parse");
		assert!(config.clients.is_empty());
	}
}
