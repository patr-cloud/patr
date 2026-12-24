//! `patr service-account revoke`.

use super::*;

/// The service account is read again once the confirmation is answered, and
/// sent back without the role.
#[tokio::test]
async fn sends_back_what_the_account_holds_without_the_role() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(
		server,
		&ids,
		vec![ids.viewer_on_workspace(), ids.editor_on_deployment()],
	)
	.await;
	mount_names(server, &ids).await;
	mount_update(server, &ids).await;

	let output = setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"revoke",
			ACCOUNT_NAME,
			"--role",
			ROLE_NAME,
			"--on",
			&format!("deployment/{DEPLOYMENT_NAME}"),
			"-y",
		],
	)
	.await
	.expect("revoking the role failed");

	assert_eq!(
		update_sent(server, &ids).await,
		UpdateServiceAccountRequest {
			service_account: account(),
			role_bindings: vec![ids.viewer_on_workspace()],
		}
	);
	assert_eq!(
		setup::routes(server)
			.await
			.iter()
			.filter(|route| **route == format!("GET {}", ids.route()))
			.count(),
		2
	);
	assert_eq!(
		output.text,
		format!(
			"Revoked {ROLE_NAME} on deployment {DEPLOYMENT_NAME} from the service account \
			 `{ACCOUNT_NAME}`"
		)
	);
}

#[tokio::test]
async fn refuses_a_role_the_account_does_not_hold() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;

	let error = setup::run(
		setup::state(ids.workspace),
		&[
			"service-account",
			"revoke",
			ACCOUNT_NAME,
			"--role",
			ROLE_NAME,
			"--on",
			"workspace",
			"-y",
		],
	)
	.await
	.unwrap_err();

	assert_eq!(
		error.to_string(),
		format!("the service account `{ACCOUNT_NAME}` doesn't hold {ROLE_NAME} on workspace")
	);
	setup::assert_no_writes(server).await;
}

#[tokio::test]
async fn needs_a_confirmation() {
	let ids = Ids::new();
	let server = setup::reset().await;

	mount_account(server, &ids, vec![ids.viewer_on_workspace()]).await;
	mount_names(server, &ids).await;

	let result = setup::run_unattended(
		setup::state(ids.workspace),
		&[
			"service-account",
			"revoke",
			ACCOUNT_NAME,
			"--role",
			VIEWER,
			"--on",
			"workspace",
		],
	)
	.await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the role was revoked without `-y`: {result:?}"
	);
	setup::assert_no_writes(server).await;
}
