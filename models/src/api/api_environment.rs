use serde::{Deserialize, Serialize};

use crate::prelude::*;

/// Which build of Patr this API server is running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "deploymentType", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DeploymentType {
	/// The hosted SaaS at `patr.cloud`. Clients hard-code its domain at build
	/// time.
	Cloud,
	/// An operator-run instance.
	#[serde(rename_all = "camelCase")]
	SelfHosted {
		/// The base domain the API is served on, which the operator picks.
		base_domain: String,
	},
}

/// Who may create an account on this API server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SignUpMode {
	/// Anyone can create an account.
	Open,
	/// Only an email address with a pending workspace invite can create an
	/// account.
	InviteOnly,
}

macros::declare_api_endpoint!(
	/// Static information about this API instance. Clients hit this
	/// unauthenticated on first load to discover the deployment type and any
	/// instance-specific values they can't know at build time.
	GetApiEnvironment,
	GET "/info",
	request_headers = {
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	response = {
		/// The version of the API server (the `CARGO_PKG_VERSION` of the
		/// `api` crate at build time).
		pub version: String,
		/// Whether this is the cloud or a self-hosted deployment. Tagged on
		/// `deploymentType`, and flattened so the variant fields appear at the
		/// top level of the response body.
		#[serde(flatten)]
		pub deployment_type: DeploymentType,
		/// Who may create an account on this instance.
		pub sign_up_mode: SignUpMode,
	},
	client_type = [ApiToken, OAuthLogin, ServiceAccount, WebLogin],
	audit_log = NoAuditLogger,
);
