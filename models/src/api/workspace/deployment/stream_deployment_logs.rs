use time::OffsetDateTime;

use super::DeploymentLog;
use crate::prelude::*;

macros::declare_stream_endpoint!(
	/// Route to get the running logs of a deployment
	StreamDeploymentLogs,
	GET "/workspace/{workspace_id}/deployment/{deployment_id}/logs/stream" {
		/// The workspace ID of the user
		pub workspace_id: Uuid,
		/// The deployment ID to get the logs for
		pub deployment_id: Uuid,
	},
	authentication = {
		AppAuthentication::<Self>::ResourcePermissionAuthenticator {
			extract_resource_id: |req| req.path.deployment_id,
			extract_workspace_id: |req| req.path.workspace_id,
			permission: Permission::Deployment(DeploymentPermission::View),
		}
	},
	request_headers = {
		/// Token used to authorize user
		pub authorization: BearerToken,
		/// The user-agent used to access this API
		pub user_agent: UserAgent,
	},
	query = {
		/// The time from which the deployment logs should be fetched. Without
		/// it, the stream opens with the newest `limit` lines on record.
		pub start_time: Option<OffsetDateTime>,
		/// The most lines from before the stream opened to send on connect.
		#[preprocess(optional(range(max = 500)))]
		pub limit: Option<u32>,
	},
	server_msg = {
		/// There is new log data for the deployment
		LogData {
			/// The deployment log entries
			logs: Vec<DeploymentLog>,
		},
	},
	client_msg = {},
	client_type = [ApiToken, OAuthLogin, ServiceAccount, WebLogin],
	audit_log = NoAuditLogger,
);
