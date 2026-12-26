use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{prelude::*, rbac::ResourceType};

/// Metadata about a single resource, resolved from its ID. An ID that does not
/// correspond to a live resource in this workspace (deleted, or owned by
/// another workspace), or that the caller isn't allowed to view, is
/// represented by a `None` entry in the response list rather than by null
/// fields here, so a `ResourceInfo` always carries a real `name` and
/// `resource_type`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "camelCase")]
pub struct ResourceInfo {
	/// The human-readable name of the resource. A managed URL has no name of
	/// its own, so its name is the URL it serves: its host, followed by its
	/// path unless the path is `/` (e.g. `app.example.com/api`).
	pub name: String,
	/// The type of the resource.
	pub resource_type: ResourceType,
}

macros::declare_api_endpoint!(
	/// Route to resolve a batch of resource IDs into their names and types. This
	/// is used, for example, to display the resources a role's permissions apply
	/// to, where only the resource IDs are stored. Any member of the workspace
	/// can call it, and it only names what the caller is allowed to view.
	GetResourcesInfo,
	POST "/workspace/{workspace_id}/resources-info" {
		/// The ID of the workspace
		pub workspace_id: Uuid
	},
	request_headers = {
		/// Token used to authorize user
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	authentication = {
		AppAuthentication::<Self>::WorkspaceMembershipAuthenticator {
			extract_workspace_id: |req| req.path.workspace_id
		}
	},
	request = {
		/// The set of resource IDs to resolve.
		#[preprocess(none)]
		pub resource_ids: BTreeSet<Uuid>,
	},
	response = {
		/// The resolved resources, one entry per requested ID, with `null` for
		/// any ID that could not be resolved in this workspace, or that the
		/// caller isn't allowed to view.
		pub resources: Vec<Option<WithId<ResourceInfo>>>,
	},
	client_type = [ApiToken, OAuthLogin, ServiceAccount, WebLogin],
	audit_log = NoAuditLogger,
);
