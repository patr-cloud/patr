use super::ManagedUrlType;
use crate::{prelude::*, utils::constants::MANAGED_URL_PATH_REGEX};

macros::declare_api_endpoint!(
	/// Route to update a managed URL configurations
	UpdateManagedURL,
	POST "/workspace/{workspace_id}/managed-url/{managed_url_id}" {
		/// The workspace ID of the user
		pub workspace_id: Uuid,
		/// The managed URL to be deleted
		pub managed_url_id: Uuid,
	},
	request_headers = {
		/// Token used to authorize user
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	authentication = {
		AppAuthentication::<Self>::ResourcePermissionAuthenticator {
			extract_resource_id: |req| req.path.managed_url_id,
			extract_workspace_id: |req| req.path.workspace_id,
			permission: Permission::ManagedURL(ManagedURLPermission::Edit),
		}
	},
	request = {
		/// The path of the URL
		#[preprocess(trim, lowercase, length(max = 255), regex = MANAGED_URL_PATH_REGEX)]
		pub path: String,
		/// The URL type (Deployment, Static Site, Proxy or Redirect)
		#[serde(flatten)]
		#[preprocess(none)]
		pub url_type: ManagedUrlType,
	},
	client_type = [ApiToken, OAuthLogin, ServiceAccount, WebLogin],
	audit_log = AppAuditLogger {
		audit_log_type: AuditLogType::ResourceUpdated,
		resource_type: ResourceType::ManagedURL,
		extract_resource_id: ResourceIdExtractor::FromRequest(|req| req.path.managed_url_id),
	},
);
