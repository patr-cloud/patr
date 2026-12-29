use std::{
	fmt::{self, Display, Formatter},
	str::FromStr,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use url::{Position, Url};

/// The Patr instance that a client talks to. The address of every service
/// comes from this one value, so a client that knows its instance can reach
/// them all.
///
/// An instance is parsed from what a person types (see its [`FromStr`]) and is
/// shown as the dashboard's address. In serde it's an optional URL string,
/// where a missing value or a `null` is Patr Cloud, so that a config struct
/// can hold it as a field with
/// `#[serde(default, skip_serializing_if = "Instance::is_cloud")]`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Instance {
	/// Patr Cloud, which serves each service on a host of its own.
	#[default]
	Cloud,
	/// A self-hosted instance, which serves every service under one address.
	/// This is the address the dashboard is opened at, such as
	/// `https://patr.example.com`.
	SelfHosted(Url),
}

impl Instance {
	/// Whether this is Patr Cloud.
	#[must_use]
	pub fn is_cloud(&self) -> bool {
		matches!(self, Self::Cloud)
	}

	/// The base URL of the REST API.
	#[must_use]
	pub fn api(&self) -> String {
		match self {
			Self::Cloud if cfg!(debug_assertions) => "http://localhost:3000".to_owned(),
			Self::Cloud => "https://api.patr.cloud".to_owned(),
			Self::SelfHosted(url) => {
				let mut url = url.clone();
				url.set_path("/api");
				url.to_string()
			}
		}
	}

	/// The address the dashboard is opened at.
	#[must_use]
	pub fn dashboard(&self) -> String {
		match self {
			Self::Cloud if cfg!(debug_assertions) => "http://localhost:3001".to_owned(),
			Self::Cloud => "https://app.patr.cloud".to_owned(),
			Self::SelfHosted(url) => url.as_str().trim_end_matches('/').to_owned(),
		}
	}

	/// The base URL of the log push proxy.
	#[must_use]
	pub fn loki(&self) -> String {
		match self {
			Self::Cloud if cfg!(debug_assertions) => "http://localhost:3003".to_owned(),
			Self::Cloud => "https://loki.patr.cloud".to_owned(),
			Self::SelfHosted(url) => {
				let mut url = url.clone();
				url.set_path("/loki");
				url.to_string()
			}
		}
	}

	/// The base URL of the metric push proxy.
	#[must_use]
	pub fn mimir(&self) -> String {
		match self {
			Self::Cloud if cfg!(debug_assertions) => "http://localhost:3005".to_owned(),
			Self::Cloud => "https://mimir.patr.cloud".to_owned(),
			Self::SelfHosted(url) => {
				let mut url = url.clone();
				url.set_path("/mimir");
				url.to_string()
			}
		}
	}

	/// The base URL of the secret store proxy, which speaks OpenBao's KV v2
	/// API.
	#[must_use]
	pub fn openbao(&self) -> String {
		match self {
			Self::Cloud if cfg!(debug_assertions) => "http://localhost:3006".to_owned(),
			Self::Cloud => "https://openbao.patr.cloud".to_owned(),
			Self::SelfHosted(url) => {
				let mut url = url.clone();
				url.set_path("/openbao");
				url.to_string()
			}
		}
	}

	/// The base URL of the static assets.
	#[must_use]
	pub fn assets(&self) -> String {
		match self {
			Self::Cloud if cfg!(debug_assertions) => "http://localhost:3004".to_owned(),
			Self::Cloud => "https://assets.patr.cloud".to_owned(),
			Self::SelfHosted(url) => {
				let mut url = url.clone();
				url.set_path("/assets");
				url.to_string()
			}
		}
	}

	/// The host of the container registry, as an image's path starts with it.
	/// It has no scheme, and has the instance's port if the instance has one.
	#[must_use]
	pub fn registry(&self) -> String {
		match self {
			Self::Cloud => "registry.patr.cloud".to_owned(),
			Self::SelfHosted(url) => url[Position::BeforeHost..Position::AfterPort].to_owned(),
		}
	}
}

impl FromStr for Instance {
	type Err = InstanceParseError;

	/// Reads an instance from the address a person gives for it. Whitespace
	/// around the address is dropped, as is a trailing slash, and an address
	/// with no scheme is taken as `https://`. A host is an IP address, or a
	/// name of letters, digits, dots and hyphens. The address of Patr Cloud's
	/// dashboard is [`Instance::Cloud`].
	fn from_str(s: &str) -> Result<Self, Self::Err> {
		let address = s.trim();
		if address.is_empty() {
			return Err(InstanceParseError::Empty);
		}

		let has_scheme = address.split_once("://").is_some_and(|(scheme, _)| {
			!scheme.is_empty() &&
				scheme
					.chars()
					.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
		});
		let url = if has_scheme {
			Url::parse(address)
		} else {
			Url::parse(&format!("https://{address}"))
		}
		.map_err(InstanceParseError::Invalid)?;

		if !matches!(url.scheme(), "http" | "https") {
			return Err(InstanceParseError::UnsupportedScheme(
				url.scheme().to_owned(),
			));
		}

		if url.domain().is_some_and(|domain| {
			domain.starts_with('-') ||
				!domain.bytes().all(|byte| {
					byte.is_ascii_lowercase() ||
						byte.is_ascii_digit() ||
						matches!(byte, b'.' | b'-')
				})
		}) {
			return Err(InstanceParseError::Invalid(
				url::ParseError::InvalidDomainCharacter,
			));
		}

		if !url.username().is_empty() ||
			url.password().is_some() ||
			url.path() != "/" ||
			url.query().is_some() ||
			url.fragment().is_some()
		{
			return Err(InstanceParseError::NotDashboardAddress(format!(
				"{}://{}",
				url.scheme(),
				&url[Position::BeforeHost..Position::AfterPort]
			)));
		}

		let instance = Self::SelfHosted(url);
		if instance.dashboard() == Self::Cloud.dashboard() {
			return Ok(Self::Cloud);
		}

		Ok(instance)
	}
}

impl Display for Instance {
	fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
		f.write_str(&self.dashboard())
	}
}

impl Serialize for Instance {
	fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
	where
		S: Serializer,
	{
		match self {
			Self::Cloud => serializer.serialize_none(),
			Self::SelfHosted(_) => serializer.serialize_some(&self.to_string()),
		}
	}
}

impl<'de> Deserialize<'de> for Instance {
	fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
	where
		D: Deserializer<'de>,
	{
		match Option::<String>::deserialize(deserializer)? {
			Some(address) => address.parse().map_err(Error::custom),
			None => Ok(Self::Cloud),
		}
	}
}

/// Why an address couldn't be read as an [`Instance`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InstanceParseError {
	/// No address was given.
	#[error("the server address is empty")]
	Empty,
	/// The address isn't a URL.
	#[error("the server address is not a valid URL: {0}")]
	Invalid(url::ParseError),
	/// The address has a scheme other than `http` or `https`.
	#[error("the server address must start with `http://` or `https://`, not `{0}://`")]
	UnsupportedScheme(String),
	/// The address has more than a scheme, a host and a port in it: a
	/// username, a password, a path, a query or a fragment. This holds the
	/// address without them.
	#[error("give only the address the dashboard is opened at, like `{0}`")]
	NotDashboardAddress(String),
}

#[cfg(test)]
mod tests {
	use serde_test::{Token, assert_tokens};

	use super::*;

	/// A config struct that holds an instance the way the CLI's state and the
	/// runner's settings do.
	#[derive(Debug, PartialEq, Serialize, Deserialize)]
	#[serde(rename_all = "camelCase")]
	struct Settings {
		/// The instance the config is for.
		#[serde(default, skip_serializing_if = "Instance::is_cloud")]
		server_url: Instance,
	}

	/// Parses an address that is a self-hosted instance's.
	fn self_hosted(address: &str) -> Instance {
		let instance = address.parse::<Instance>().unwrap();
		assert!(!instance.is_cloud(), "{address} parsed as Patr Cloud");
		instance
	}

	#[test]
	fn cloud_is_the_default() {
		assert_eq!(Instance::default(), Instance::Cloud);
		assert!(Instance::Cloud.is_cloud());
		assert!(!self_hosted("https://patr.example.com").is_cloud());
	}

	/// A debug build's Patr Cloud is a local API, which serves each host on a
	/// port of its own.
	#[test]
	fn cloud_services() {
		let instance = Instance::Cloud;
		if cfg!(debug_assertions) {
			assert_eq!(instance.api(), "http://localhost:3000");
			assert_eq!(instance.dashboard(), "http://localhost:3001");
			assert_eq!(instance.loki(), "http://localhost:3003");
			assert_eq!(instance.assets(), "http://localhost:3004");
			assert_eq!(instance.mimir(), "http://localhost:3005");
			assert_eq!(instance.openbao(), "http://localhost:3006");
		} else {
			assert_eq!(instance.api(), "https://api.patr.cloud");
			assert_eq!(instance.dashboard(), "https://app.patr.cloud");
			assert_eq!(instance.loki(), "https://loki.patr.cloud");
			assert_eq!(instance.assets(), "https://assets.patr.cloud");
			assert_eq!(instance.mimir(), "https://mimir.patr.cloud");
			assert_eq!(instance.openbao(), "https://openbao.patr.cloud");
		}
		assert_eq!(instance.registry(), "registry.patr.cloud");
	}

	#[test]
	fn self_hosted_services() {
		let instance = self_hosted("https://patr.example.com");
		assert_eq!(instance.api(), "https://patr.example.com/api");
		assert_eq!(instance.dashboard(), "https://patr.example.com");
		assert_eq!(instance.registry(), "patr.example.com");
		assert_eq!(instance.loki(), "https://patr.example.com/loki");
		assert_eq!(instance.assets(), "https://patr.example.com/assets");
		assert_eq!(instance.mimir(), "https://patr.example.com/mimir");
		assert_eq!(instance.openbao(), "https://patr.example.com/openbao");
	}

	#[test]
	fn self_hosted_services_keep_the_port() {
		let instance = self_hosted("http://localhost:4000");
		assert_eq!(instance.api(), "http://localhost:4000/api");
		assert_eq!(instance.dashboard(), "http://localhost:4000");
		assert_eq!(instance.registry(), "localhost:4000");
		assert_eq!(instance.loki(), "http://localhost:4000/loki");
		assert_eq!(instance.assets(), "http://localhost:4000/assets");
		assert_eq!(instance.mimir(), "http://localhost:4000/mimir");
		assert_eq!(instance.openbao(), "http://localhost:4000/openbao");
	}

	#[test]
	fn default_port_is_dropped() {
		assert_eq!(
			self_hosted("https://patr.example.com:443"),
			self_hosted("https://patr.example.com")
		);
		assert_eq!(
			self_hosted("http://patr.example.com:80").registry(),
			"patr.example.com"
		);
		assert_eq!(
			self_hosted("http://patr.example.com:443").registry(),
			"patr.example.com:443"
		);
	}

	#[test]
	fn ip_address_hosts() {
		let instance = self_hosted("192.168.1.10:4000");
		assert_eq!(instance.api(), "https://192.168.1.10:4000/api");
		assert_eq!(instance.registry(), "192.168.1.10:4000");

		let instance = self_hosted("http://[::1]:4000");
		assert_eq!(instance.api(), "http://[::1]:4000/api");
		assert_eq!(instance.registry(), "[::1]:4000");
	}

	#[test]
	fn surrounding_whitespace_is_trimmed() {
		assert_eq!(
			self_hosted("  https://patr.example.com\n"),
			self_hosted("https://patr.example.com")
		);
	}

	#[test]
	fn no_scheme_means_https() {
		assert_eq!(
			self_hosted("patr.example.com").dashboard(),
			"https://patr.example.com"
		);
		assert_eq!(
			self_hosted("patr.example.com:8443").dashboard(),
			"https://patr.example.com:8443"
		);
		assert_eq!(
			self_hosted("localhost:4000").dashboard(),
			"https://localhost:4000"
		);
	}

	#[test]
	fn http_is_kept() {
		assert_eq!(
			self_hosted("http://patr.example.com").dashboard(),
			"http://patr.example.com"
		);
	}

	#[test]
	fn scheme_and_host_are_lowercased() {
		assert_eq!(
			self_hosted("HTTPS://Patr.Example.com"),
			self_hosted("https://patr.example.com")
		);
	}

	#[test]
	fn trailing_slash_is_dropped() {
		assert_eq!(
			self_hosted("https://patr.example.com/"),
			self_hosted("https://patr.example.com")
		);
		assert_eq!(
			self_hosted("patr.example.com:8443/").dashboard(),
			"https://patr.example.com:8443"
		);
	}

	#[test]
	fn empty_address_is_an_error() {
		assert_eq!("".parse::<Instance>(), Err(InstanceParseError::Empty));
		assert_eq!(" \n".parse::<Instance>(), Err(InstanceParseError::Empty));
	}

	#[test]
	fn invalid_url_is_an_error() {
		for address in ["https://", "patr.example.com:port", "patr example.com"] {
			assert!(
				matches!(
					address.parse::<Instance>(),
					Err(InstanceParseError::Invalid(_))
				),
				"{address}"
			);
		}
	}

	/// A host goes into a web page and a command line as it is, so it holds
	/// nothing that means something there.
	#[test]
	fn other_characters_in_a_host_are_an_error() {
		for address in [
			"https://x\"onerror=alert(1)+\"",
			"https://patr'.example.com",
			"https://$(id).example.com",
			"https://patr;id.example.com",
			"https://patr_api.example.com",
			"https://-patr.example.com",
		] {
			assert_eq!(
				address.parse::<Instance>(),
				Err(InstanceParseError::Invalid(
					url::ParseError::InvalidDomainCharacter
				)),
				"{address}"
			);
		}

		self_hosted("https://xn--bcher-kva.example.com");
		self_hosted("https://bücher.example.com");
		self_hosted("https://patr-1.internal:8443");
	}

	#[test]
	fn other_schemes_are_an_error() {
		for scheme in ["ftp", "ws", "wss", "file", "patr"] {
			assert_eq!(
				format!("{scheme}://patr.example.com").parse::<Instance>(),
				Err(InstanceParseError::UnsupportedScheme(scheme.to_owned())),
			);
		}
	}

	#[test]
	fn more_than_the_dashboard_address_is_an_error() {
		for address in [
			"https://patr.example.com/api",
			"patr.example.com/api",
			"https://patr.example.com/login/",
			"https://admin@patr.example.com",
			"https://admin:hunter2@patr.example.com",
			"https://patr.example.com?workspace=personal",
			"patr.example.com/?next=https://patr.example.com",
			"https://patr.example.com#top",
		] {
			assert_eq!(
				address.parse::<Instance>(),
				Err(InstanceParseError::NotDashboardAddress(
					"https://patr.example.com".to_owned()
				)),
				"{address}"
			);
		}
		assert_eq!(
			"http://localhost:4000/api".parse::<Instance>(),
			Err(InstanceParseError::NotDashboardAddress(
				"http://localhost:4000".to_owned()
			))
		);
	}

	/// The message names the address to give, and leaves out a password that
	/// was in the one it was given.
	#[test]
	fn error_says_which_address_to_give() {
		assert_eq!(
			"https://admin:hunter2@patr.example.com/api"
				.parse::<Instance>()
				.unwrap_err()
				.to_string(),
			"give only the address the dashboard is opened at, like `https://patr.example.com`"
		);
	}

	/// A debug build's Patr Cloud is a local API, so its dashboard is the one
	/// on that API's port.
	#[test]
	fn the_cloud_dashboard_is_cloud() {
		let addresses = if cfg!(debug_assertions) {
			[
				"http://localhost:3001",
				"http://localhost:3001/",
				" HTTP://LocalHost:3001 ",
			]
		} else {
			[
				"app.patr.cloud",
				"https://app.patr.cloud/",
				" HTTPS://App.Patr.Cloud ",
			]
		};
		for address in addresses {
			assert_eq!(
				address.parse::<Instance>(),
				Ok(Instance::Cloud),
				"{address}"
			);
		}
	}

	#[test]
	fn other_hosts_are_self_hosted() {
		for address in [
			"patr.cloud",
			"api.patr.cloud",
			"acme.patr.cloud",
			"http://app.patr.cloud",
			"app.patr.cloud.example.com",
			"patr.example.com",
		] {
			self_hosted(address);
		}
	}

	#[test]
	fn displays_as_the_dashboard_address() {
		assert_eq!(
			self_hosted("patr.example.com:8443/").to_string(),
			"https://patr.example.com:8443"
		);
		assert_eq!(Instance::Cloud.to_string(), Instance::Cloud.dashboard());
	}

	#[test]
	fn serde_is_an_optional_string() {
		assert_tokens(&Instance::Cloud, &[Token::None]);
		assert_tokens(
			&self_hosted("https://patr.example.com"),
			&[Token::Some, Token::Str("https://patr.example.com")],
		);
	}

	#[test]
	fn json_absent_or_null_is_cloud() {
		for json in ["{}", r#"{"serverUrl":null}"#] {
			assert_eq!(
				serde_json::from_str::<Settings>(json).unwrap().server_url,
				Instance::Cloud,
				"{json}"
			);
		}
		assert_eq!(serde_json::to_string(&Instance::Cloud).unwrap(), "null");
		assert_eq!(
			serde_json::to_string(&Settings {
				server_url: Instance::Cloud
			})
			.unwrap(),
			"{}"
		);
	}

	#[test]
	fn json_string_is_parsed() {
		let settings =
			serde_json::from_str::<Settings>(r#"{"serverUrl":"patr.example.com/"}"#).unwrap();
		assert_eq!(settings.server_url, self_hosted("https://patr.example.com"));

		let json = serde_json::to_string(&settings).unwrap();
		assert_eq!(json, r#"{"serverUrl":"https://patr.example.com"}"#);
		assert_eq!(serde_json::from_str::<Settings>(&json).unwrap(), settings);

		assert_eq!(
			serde_json::from_value::<Settings>(serde_json::json!({
				"serverUrl": Instance::Cloud.dashboard()
			}))
			.unwrap()
			.server_url,
			Instance::Cloud
		);
	}

	#[test]
	fn json_string_that_is_not_an_instance_is_an_error() {
		let error = serde_json::from_str::<Settings>(r#"{"serverUrl":"patr.example.com/api"}"#)
			.unwrap_err()
			.to_string();
		assert!(
			error.contains(
				"give only the address the dashboard is opened at, like `https://patr.example.com`"
			),
			"{error}"
		);
		assert!(serde_json::from_str::<Settings>(r#"{"serverUrl":4000}"#).is_err());
	}
}
