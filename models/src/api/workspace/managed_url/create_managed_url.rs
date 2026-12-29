use super::ManagedUrlType;
use crate::{prelude::*, utils::constants::MANAGED_URL_PATH_REGEX};

macros::declare_api_endpoint!(
	/// Route to create a new managed URL
	CreateManagedURL,
	POST "/workspace/{workspace_id}/managed-url" {
		/// The workspace ID of the user
		pub workspace_id: Uuid,
	},
	request_headers = {
		/// Token used to authorize user
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	authentication = {
		  AppAuthentication::<Self>::ResourcePermissionAuthenticator {
			extract_resource_id: |req| req.path.workspace_id,
			extract_workspace_id: |req| req.path.workspace_id,
			permission: Permission::ManagedURL(ManagedURLPermission::Add)
		}
	},
	request = {
		/// The sub domain of the URL
		#[preprocess(trim, lowercase)]
		pub sub_domain: String,
		/// The domain ID
		#[preprocess(none)]
		pub domain_id: Uuid,
		/// The path of the URL
		#[preprocess(trim, lowercase, length(max = 255), regex = MANAGED_URL_PATH_REGEX)]
		pub path: String,
		/// The URL type (Deployment, Static Site, Proxy or Redirect)
		#[serde(flatten)]
		#[preprocess(none)]
		pub url_type: ManagedUrlType,
	},
	response = {
		/// The new managed URL ID
		#[serde(flatten)]
		pub id: OnlyId,
	},
	client_type = [ApiToken, OAuthLogin, ServiceAccount, WebLogin],
	audit_log = AppAuditLogger {
		audit_log_type: AuditLogType::ResourceCreated,
		resource_type: ResourceType::ManagedURL,
		extract_resource_id: ResourceIdExtractor::FromResponse(|res| res.body.id.id),
	},
);
