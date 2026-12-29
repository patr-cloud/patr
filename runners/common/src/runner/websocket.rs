use std::{
	collections::{BTreeMap, BTreeSet},
	pin::pin,
};

use ::time::OffsetDateTime;
use futures::{
	SinkExt,
	StreamExt,
	future::{self, Either},
};
use http::StatusCode;
use models::{
	api::workspace::{
		deployment::*,
		domain::{
			GetDomainInfoInWorkspacePath,
			GetDomainInfoInWorkspaceRequest,
			GetDomainInfoInWorkspaceRequestHeaders,
		},
		managed_url::{
			ListManagedURLPath,
			ListManagedURLRequest,
			ListManagedURLRequestHeaders,
			ManagedUrlType,
		},
		runner::*,
		secret::{
			ListSecretsForWorkspacePath,
			ListSecretsForWorkspaceRequest,
			ListSecretsForWorkspaceRequestHeaders,
		},
	},
	utils::ResourceSearcher,
};
use tokio::{
	sync::mpsc,
	time::{self, Duration},
};

use super::db_helpers;
use crate::prelude::*;

/// Sync the local database with the upstream APIs. This function will connect
/// to the server and listen for messages from the server. It will notify the
/// controller to reconcile the resources that are changed on the server, and
/// send the server what the controller observes. This function will exit if
/// the exit signal is received, or if the database keeps failing.
#[instrument(skip_all)]
pub async fn run<E>(
	config: RunnerSettings<E::Settings>,
	executor: E,
	database: sqlx::Pool<DatabaseType>,
	reconcile_sender: mpsc::UnboundedSender<Key>,
	mut status_receiver: mpsc::UnboundedReceiver<(Uuid, ObservedDeploymentStatus)>,
) -> Result<!, RunnerError>
where
	E: RunnerExecutor + Send + Sync + 'static,
{
	let RunnerSettings {
		instance,
		workspace_id,
		runner_id,
		api_token,
		user_agent,
		..
	} = config.clone();
	// How long to wait before connecting again. It doubles up to a minute, and
	// starts over once connected.
	let mut backoff = constants::WEBSOCKET_INITIAL_BACKOFF;
	// What a `patr` command logged for this host needs to reach this instance
	let server_flag = if instance.is_cloud() {
		String::new()
	} else {
		format!(" --server {instance}")
	};

	info!("Syncing local database with upstream APIs");

	if E::runner_exposure_type(&config).is_private() && !instance.is_cloud() {
		error!(
			"Runner {runner_id} is set to the `private` exposure, which needs Patr Cloud's \
			 tunnel, but {instance} is a self-hosted instance and has none, so nothing outside \
			 this machine can reach this runner's deployments. Set `runnerExposureType` in the \
			 runner's config to `publicIP` (with `ipAddresses`) or `publicDNS` (with `dnsName`), \
			 then restart the runner service."
		);
	}

	info!("Connecting to the server");
	// Connect to the server infinitely until the exit signal is received
	'main: loop {
		let response = time::timeout(
			constants::WEBSOCKET_CONNECT_TIMEOUT,
			client::stream_request(
				&instance.api(),
				ApiRequest::<StreamRunnerDataForWorkspaceRequest>::builder()
					.path(StreamRunnerDataForWorkspacePath {
						workspace_id,
						runner_id,
					})
					.headers(StreamRunnerDataForWorkspaceRequestHeaders {
						authorization: api_token.clone(),
						user_agent: user_agent.clone(),
					})
					.build(),
			),
		)
		.with_cancel_check()
		.await?;

		// Clear any queued messages in the receiver to avoid processing stale updates
		// The resync on the new connection queues every key, which produces them again
		let queued_messages = status_receiver.len();
		status_receiver
			.recv_many(&mut vec![], queued_messages)
			.await;

		let Ok(response) = response.inspect_err(|_| {
			error!(
				"Failed to connect to the server: timed out after {:?}",
				constants::WEBSOCKET_CONNECT_TIMEOUT
			);
		}) else {
			// Retry after the backoff, but break if the exit signal is received
			error!("Retrying in {backoff:?}");
			time::sleep(backoff).with_cancel_check().await?;
			backoff = (backoff * 2).min(constants::WEBSOCKET_MAX_RECONNECT_BACKOFF);
			continue 'main;
		};

		let Ok(stream) = response.inspect_err(|err| {
			// Keep retrying even when the fix is out of our hands: exiting would
			// only have systemd restart us into the same rejection.
			match (err.status_code, &err.body.error) {
				(StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN, _) |
				(_, ErrorType::MalformedApiToken) => {
					error!(
						"Upstream rejected the API token of runner {runner_id} in workspace \
						 {workspace_id} ({}: {}). It was probably regenerated, or the runner was \
						 deleted. Run `patr runner setup reconnect {runner_id} -w \
						 {workspace_id}{server_flag}` on this host to write a new token to \
						 `apiToken` in the runner's config (it regenerates the token if the CLI is \
						 logged in; otherwise use Regenerate token on the runner's page in the \
						 dashboard and paste it), then restart the runner service.",
						err.status_code, err.body.message
					);
				}
				(_, ErrorType::RunnerAlreadyConnected) => {
					error!(
						"Upstream says runner {runner_id} is already connected. This clears \
						 within two minutes if the runner restarted abruptly. If it persists, \
						 another machine is running this runner: stop it there, or move the \
						 runner here with `patr runner setup reconnect {runner_id} -w \
						 {workspace_id}{server_flag}`, which regenerates its token and \
						 disconnects the other machine, then restart the runner service."
					);
				}
				_ => error!("Failed to connect to the server: {:?}", err),
			}
		}) else {
			// Retry after the backoff, but break if the exit signal is received
			error!("Retrying in {backoff:?}");
			time::sleep(backoff).with_cancel_check().await?;
			backoff = (backoff * 2).min(constants::WEBSOCKET_MAX_RECONNECT_BACKOFF);
			continue 'main;
		};
		info!("Connected to the server");

		let mut pinned_stream = pin!(stream);
		// Intentionally set to zero so that we sync immediately upon start
		let mut pinned_sleeper = Box::pin(time::sleep(Duration::from_secs(0)));

		// The server streams nothing, and shows the runner as disconnected, until
		// it has the handshake
		let Ok(()) = pinned_stream
			.send(StreamRunnerDataForWorkspaceClientMsg::Handshake {
				// CI bakes the channel's full version (e.g. `0.18.0-alpha.1`) into
				// PATR_BUILD_VERSION; Cargo.toml only ever holds the bare release.
				version: option_env!("PATR_BUILD_VERSION")
					.unwrap_or(env!("CARGO_PKG_VERSION"))
					.parse()
					.expect("PATR_BUILD_VERSION must be a valid semver"),
				exposure_type: E::runner_exposure_type(&config),
			})
			.await
			.inspect_err(|err| {
				error!("Failed to send handshake: {:?}", err);
			})
		else {
			// Retry after the backoff, but break if the exit signal is received
			error!("Retrying in {backoff:?}");
			time::sleep(backoff).with_cancel_check().await?;
			backoff = (backoff * 2).min(constants::WEBSOCKET_MAX_RECONNECT_BACKOFF);
			continue 'main;
		};
		backoff = constants::WEBSOCKET_INITIAL_BACKOFF;

		// The API can regenerate the tunnel token, so it is fetched on every
		// connect.
		if E::runner_exposure_type(&config).is_private() {
			match client::make_request(
				&instance.api(),
				ApiRequest::<GetIngressTokenForRunnerRequest>::builder()
					.path(GetIngressTokenForRunnerPath {
						workspace_id,
						runner_id,
					})
					.query(())
					.headers(GetIngressTokenForRunnerRequestHeaders {
						authorization: api_token.clone(),
						user_agent: user_agent.clone(),
					})
					.body(GetIngressTokenForRunnerRequest)
					.build(),
			)
			.await
			{
				Ok(response) => match executor.update_ingress_token(response.body.token).await {
					Ok(true) => _ = reconcile_sender.send(Key::System),
					Ok(false) => {}
					Err(err) => error!(%err, "Failed to store the tunnel token"),
				},
				Err(err) => warn!(error = %err.body.error, "Failed to fetch the tunnel token"),
			}
		}

		// How many resyncs in a row have failed, which sets how long until the
		// next one, and how many of those failed at the database.
		let mut failures = 0u32;
		let mut failed_writes = 0u32;

		trace!("Syncing all resources before starting streaming");
		'message: loop {
			let Some(stream_message) = future::select(
				&mut pinned_sleeper,
				future::select(pinned_stream.next(), Box::pin(status_receiver.recv())),
			)
			.with_cancel_check()
			.await?
			.into_right() else {
				// Every 15 minutes, resync all resources to make sure everything is fine
				info!("Resyncing all resources with upstream to make sure everything is fine");
				if let Err(err) =
					resync_all_resources_with_upstream(&config, &database, &reconcile_sender).await
				{
					failures += 1;
					error!("Failed to sync all resources: {:?}", err);
					// A failed fetch heals on its own. A database that can't be
					// written doesn't, and nothing else notices it: on a full disk
					// reads keep working, while the desired state silently stops
					// updating.
					if matches!(err, RunnerError::DatabaseError(_)) {
						failed_writes += 1;
						if failed_writes >= constants::WEBSOCKET_MAX_FAILED_RESYNC_WRITES {
							return Err(err);
						}
					}

					// The connection stays up, and the resync is retried sooner
					let retry_in = constants::WEBSOCKET_INITIAL_BACKOFF
						.saturating_mul(2u32.saturating_pow(failures))
						.min(constants::WEBSOCKET_RESYNC_INTERVAL);
					error!("Retrying in {retry_in:?}");
					pinned_sleeper = Box::pin(time::sleep(retry_in));

					continue 'message;
				}

				info!("All resources synced successfully");
				failures = 0;
				failed_writes = 0;

				pinned_sleeper = Box::pin(time::sleep(constants::WEBSOCKET_RESYNC_INTERVAL));

				continue 'message;
			};

			let reconcile_message = match stream_message {
				Either::Left((reconcile_message, _)) => reconcile_message,
				Either::Right((executor_message, _)) => {
					let Some((id, status)) = executor_message else {
						// The executor message channel has been closed. This should not happen
						error!("Executor message channel has been closed");
						continue 'message;
					};
					let client_msg =
						StreamRunnerDataForWorkspaceClientMsg::DeploymentStatusUpdated {
							id,
							status,
						};
					let Ok(()) = pinned_stream.send(client_msg).await.inspect_err(|err| {
						error!("Failed to send client message: {:?}", err);
						error!("Retrying connection to server");
					}) else {
						break 'message;
					};

					continue 'message;
				}
			};

			match reconcile_message {
				Some(Ok(response)) => {
					if let Err(err) =
						handle_server_message(&config, &database, &reconcile_sender, response).await
					{
						// Failed to handle the message. The connection stays up, and a
						// resync brings the database to where the message would have.
						// One that is already being retried keeps its time
						error!("Failed to handle the message: {err}");
						if failures == 0 {
							pinned_sleeper = Box::pin(time::sleep(Duration::from_secs(0)));
						}
					}
				}
				Some(Err(err)) => {
					// Data from the websocket failed. A message that can't be read is
					// handled like one that failed. If it was the connection that
					// failed, the stream ends next
					error!("Failed to read the message: {:?}", err);
					if failures == 0 {
						pinned_sleeper = Box::pin(time::sleep(Duration::from_secs(0)));
					}
				}
				None => {
					// Websocket disconnected. Reconnect
					error!("Connection to server closed");

					break 'message;
				}
			}
		}

		// Retry after the backoff, but break if the exit signal is received
		error!("Retrying in {backoff:?}");
		time::sleep(backoff).with_cancel_check().await?;
		backoff = (backoff * 2).min(constants::WEBSOCKET_MAX_RECONNECT_BACKOFF);
	}
}

/// Handle a message from the server. This function will write the message to
/// the database, in one transaction, and notify the controller to reconcile
/// the resources that the message is for.
async fn handle_server_message<S>(
	config: &RunnerSettings<S>,
	database: &sqlx::Pool<DatabaseType>,
	reconcile_sender: &mpsc::UnboundedSender<Key>,
	msg: StreamRunnerDataForWorkspaceServerMsg,
) -> Result<(), RunnerError> {
	use StreamRunnerDataForWorkspaceServerMsg::*;

	match msg {
		DeploymentUpdated {
			deployment,
			running_details,
		} => {
			if deployment.runner != config.runner_id {
				// A deployment that moves off this runner arrives as a
				// `DeploymentDeleted`, so this one was never ours.
				warn!(
					deployment_id = %deployment.id,
					"Received a deployment for another runner — ignoring"
				);
				return Ok(());
			}
			let deployment_id = deployment.id;
			let mut transaction = database.begin().await?;
			db_helpers::upsert_deployment_in_database(
				&mut transaction,
				deployment,
				running_details,
			)
			.await?;
			transaction.commit().await?;
			// Its ports and whether it should run decide routes.
			_ = reconcile_sender.send(Key::Deployment(deployment_id));
			_ = reconcile_sender.send(Key::System);
		}
		DeploymentDeleted { id } => {
			// The controller removes the rows once nothing of the deployment
			// is left on the backend.
			let mut transaction = database.begin().await?;
			db_helpers::mark_deployment_deleted_in_database(&mut transaction, id).await?;
			transaction.commit().await?;
			_ = reconcile_sender.send(Key::Deployment(id));
			_ = reconcile_sender.send(Key::System);
		}
		ManagedUrlUpdated { managed_url } => {
			let ManagedUrlType::ProxyDeployment {
				deployment_id,
				port,
			} = managed_url.url_type
			else {
				// Server should only stream ProxyDeployment URLs to the runner;
				// drop anything else defensively.
				warn!(
					id = %managed_url.id,
					"Received non-ProxyDeployment managed URL on stream — ignoring"
				);
				return Ok(());
			};
			let domain = client::make_request(
				&config.instance.api(),
				ApiRequest::<GetDomainInfoInWorkspaceRequest>::builder()
					.path(GetDomainInfoInWorkspacePath {
						workspace_id: config.workspace_id,
						domain_id: managed_url.domain_id,
					})
					.query(())
					.headers(GetDomainInfoInWorkspaceRequestHeaders {
						authorization: config.api_token.clone(),
						user_agent: config.user_agent.clone(),
					})
					.body(GetDomainInfoInWorkspaceRequest)
					.build(),
			)
			.await
			.map_err(|err| RunnerError::UpstreamServerError(err.body.error))?
			.body
			.workspace_domain
			.data
			.name;
			let host = if managed_url.sub_domain == "@" {
				domain
			} else {
				format!("{}.{}", managed_url.sub_domain, domain)
			};
			let mut transaction = database.begin().await?;
			db_helpers::upsert_managed_url_in_database(
				&mut transaction,
				managed_url.id,
				&host,
				&managed_url.path,
				deployment_id,
				port,
			)
			.await?;
			transaction.commit().await?;
			_ = reconcile_sender.send(Key::System);
		}
		ManagedUrlDeleted { id } => {
			let mut transaction = database.begin().await?;
			db_helpers::delete_managed_url_in_database(&mut transaction, id).await?;
			transaction.commit().await?;
			_ = reconcile_sender.send(Key::System);
		}
		SecretUpdated { id, last_updated } => {
			let mut transaction = database.begin().await?;
			db_helpers::upsert_secret_in_database(&mut transaction, id, last_updated).await?;
			let deployment_ids = query!(
				r#"
				SELECT DISTINCT
					deployment_id
				FROM
					deployment_environment_variable
				WHERE
					secret_id = $1;
				"#,
				id
			)
			.fetch_all(&mut *transaction)
			.await?;
			transaction.commit().await?;
			// The secret's version is part of each deployment's spec hash, so
			// the deployments that use it are applied again.
			for row in deployment_ids {
				_ = reconcile_sender.send(Key::Deployment(row.deployment_id));
			}
		}
		HandshakeRequired => {
			warn!("Server requested handshake to be sent again");
		}
	}

	Ok(())
}

/// Resync all the resources that the runner is responsible for. This function
/// will sync the local database with the upstream API, making sure both are in
/// sync. Everything is fetched first: this
/// runner's deployments, their managed URLs and the workspace's secrets. Then
/// one transaction writes what differs, and every key is queued.
///
/// A failed fetch (a 429, a 5xx, a dropped connection) returns before anything
/// is written, instead of reading as resources that were deleted.
async fn resync_all_resources_with_upstream<S: Clone>(
	config: &RunnerSettings<S>,
	database: &sqlx::Pool<DatabaseType>,
	reconcile_sender: &mpsc::UnboundedSender<Key>,
) -> Result<(), RunnerError> {
	let RunnerSettings {
		instance,
		workspace_id,
		runner_id,
		api_token,
		user_agent,
		..
	} = config.clone();

	info!("Starting full resync with upstream API");

	// All the fetches need to happen first, before anything is written. What is
	// fetched for one resource depends on another (only the managed URLs of the
	// deployments listed here are kept), and a fetch that fails must leave the
	// database as it was
	//
	// First fetch all upstream resources. Then, for each kind of resource, remove
	// from local what upstream doesn't have, and write the things that upstream
	// has changed / added that local doesn't have. A deployment that upstream
	// doesn't have is only marked as deleted: the controller removes it once
	// nothing of it is left on the backend

	let mut listed_deployments = BTreeMap::<Uuid, (Deployment, DeploymentRunningDetails)>::new();
	let mut page = 0usize;
	let mut total = None;

	loop {
		let response = client::make_request(
			&instance.api(),
			ApiRequest::<ListDeploymentRequest>::builder()
				.path(ListDeploymentPath { workspace_id })
				.query(ListResourceQuery {
					sort: Default::default(),
					search: DeploymentSearchParams {
						runner: Some(ResourceSearcher {
							resource_id: runner_id,
						}),
						..Default::default()
					},
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page,
					additional_query: (),
				})
				.headers(ListDeploymentRequestHeaders {
					authorization: api_token.clone(),
					user_agent: user_agent.clone(),
				})
				.body(ListDeploymentRequest)
				.build(),
		)
		.await
		.map_err(|err| RunnerError::UpstreamServerError(err.body.error))?;

		// The pages are read by offset, so a row that goes between two of them
		// moves the rest up, and the next page skips one. The total changing
		// is how that shows, and the resync starts over.
		if *total.get_or_insert(response.headers.total_count.0) != response.headers.total_count.0 {
			return Err(RunnerError::host(
				"the deployments changed while they were being listed",
			));
		}

		for deployment in response.body.deployments {
			let info = client::make_request(
				&instance.api(),
				ApiRequest::<GetDeploymentInfoRequest>::builder()
					.path(GetDeploymentInfoPath {
						workspace_id,
						deployment_id: deployment.id,
					})
					.query(())
					.headers(GetDeploymentInfoRequestHeaders {
						authorization: api_token.clone(),
						user_agent: user_agent.clone(),
					})
					.body(GetDeploymentInfoRequest)
					.build(),
			)
			.await
			.map_err(|err| RunnerError::UpstreamServerError(err.body.error))?
			.body;

			// It may have moved to another runner since it was listed.
			if info.deployment.runner != runner_id {
				continue;
			}
			listed_deployments.insert(
				info.deployment.id,
				(info.deployment.data, info.running_details),
			);
		}

		if (page + 1) * ListResourceQuery::DEFAULT_PAGE_SIZE >= response.headers.total_count.0 {
			break;
		}
		page += 1;
	}

	// Every managed URL in the workspace that proxies to one of those
	// deployments, with its domain resolved to a host. Each domain is looked
	// up once.
	let mut listed_managed_urls = BTreeMap::<Uuid, (String, String, Uuid, u16)>::new();
	let mut domains = BTreeMap::<Uuid, String>::new();
	let mut page = 0usize;
	let mut total = None;

	loop {
		let response = client::make_request(
			&instance.api(),
			ApiRequest::<ListManagedURLRequest>::builder()
				.path(ListManagedURLPath { workspace_id })
				.query(ListResourceQuery {
					sort: Default::default(),
					search: Default::default(),
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page,
					additional_query: (),
				})
				.headers(ListManagedURLRequestHeaders {
					authorization: api_token.clone(),
					user_agent: user_agent.clone(),
				})
				.body(ListManagedURLRequest)
				.build(),
		)
		.await
		.map_err(|err| RunnerError::UpstreamServerError(err.body.error))?;

		if *total.get_or_insert(response.headers.total_count.0) != response.headers.total_count.0 {
			return Err(RunnerError::host(
				"the managed URLs changed while they were being listed",
			));
		}

		for managed_url in response.body.urls {
			let ManagedUrlType::ProxyDeployment {
				deployment_id,
				port,
			} = managed_url.url_type
			else {
				continue;
			};
			if !listed_deployments.contains_key(&deployment_id) {
				continue;
			}

			let domain = match domains.get(&managed_url.domain_id) {
				Some(domain) => domain.clone(),
				None => {
					let domain = client::make_request(
						&instance.api(),
						ApiRequest::<GetDomainInfoInWorkspaceRequest>::builder()
							.path(GetDomainInfoInWorkspacePath {
								workspace_id,
								domain_id: managed_url.domain_id,
							})
							.query(())
							.headers(GetDomainInfoInWorkspaceRequestHeaders {
								authorization: api_token.clone(),
								user_agent: user_agent.clone(),
							})
							.body(GetDomainInfoInWorkspaceRequest)
							.build(),
					)
					.await
					.map_err(|err| RunnerError::UpstreamServerError(err.body.error))?
					.body
					.workspace_domain
					.data
					.name;

					domains.insert(managed_url.domain_id, domain.clone());
					domain
				}
			};
			let host = if managed_url.sub_domain == "@" {
				domain
			} else {
				format!("{}.{}", managed_url.sub_domain, domain)
			};
			listed_managed_urls.insert(
				managed_url.id,
				(host, managed_url.data.path, deployment_id, port),
			);
		}

		if (page + 1) * ListResourceQuery::DEFAULT_PAGE_SIZE >= response.headers.total_count.0 {
			break;
		}
		page += 1;
	}

	// When each secret's value last changed, so a rotation missed while
	// disconnected still re-applies the deployments using it.
	let mut listed_secrets = BTreeMap::<Uuid, OffsetDateTime>::new();
	let mut page = 0usize;
	let mut total = None;

	loop {
		let response = client::make_request(
			&instance.api(),
			ApiRequest::<ListSecretsForWorkspaceRequest>::builder()
				.path(ListSecretsForWorkspacePath { workspace_id })
				.query(ListResourceQuery {
					sort: Default::default(),
					search: Default::default(),
					count: ListResourceQuery::DEFAULT_PAGE_SIZE,
					page,
					additional_query: (),
				})
				.headers(ListSecretsForWorkspaceRequestHeaders {
					authorization: api_token.clone(),
					user_agent: user_agent.clone(),
				})
				.body(ListSecretsForWorkspaceRequest)
				.build(),
		)
		.await
		.map_err(|err| RunnerError::UpstreamServerError(err.body.error))?;

		if *total.get_or_insert(response.headers.total_count.0) != response.headers.total_count.0 {
			return Err(RunnerError::host(
				"the secrets changed while they were being listed",
			));
		}

		for secret in response.body.secrets {
			listed_secrets.insert(secret.id, secret.data.last_updated);
		}

		if (page + 1) * ListResourceQuery::DEFAULT_PAGE_SIZE >= response.headers.total_count.0 {
			break;
		}
		page += 1;
	}

	// What the database has now, so that only what differs is written.
	let local_deployment_ids = query!(
		r#"
		SELECT
			id
		FROM
			deployment;
		"#
	)
	.fetch_all(database)
	.await?
	.into_iter()
	.map(|row| row.id)
	.collect::<BTreeSet<_>>();
	let listed_deployment_ids = listed_deployments.keys().copied().collect::<BTreeSet<_>>();

	let mut changed_deployments = Vec::new();
	for (deployment_id, (deployment, running_details)) in listed_deployments {
		// The status and the runner aren't stored, so a deployment read back
		// from the database has placeholders for them.
		let deployment = Deployment {
			status: DeploymentStatus::Observed(ObservedDeploymentStatus::Unknown),
			runner: Uuid::nil(),
			..deployment
		};
		match db_helpers::get_local_deployment_info(database, deployment_id).await {
			Ok((local, local_running_details))
				if local == deployment && local_running_details == running_details => {}
			Ok(_) | Err(RunnerError::UpstreamServerError(ErrorType::ResourceDoesNotExist)) => {
				changed_deployments.push((deployment_id, deployment, running_details));
			}
			Err(err) => return Err(err),
		}
	}

	let local_managed_urls = query!(
		r#"
		SELECT
			id,
			host,
			path,
			deployment_id,
			port
		FROM
			managed_url;
		"#
	)
	.fetch_all(database)
	.await?
	.into_iter()
	.map(|row| (row.id, (row.host, row.path, row.deployment_id, row.port)))
	.collect::<BTreeMap<_, _>>();

	let local_secrets = query!(
		r#"
		SELECT
			id,
			last_updated
		FROM
			secret;
		"#
	)
	.fetch_all(database)
	.await?
	.into_iter()
	.map(|row| (row.id, row.last_updated))
	.collect::<BTreeMap<_, _>>();

	let mut transaction = database.begin().await?;

	// A deployment the API no longer lists is marked as deleted. Before
	// anything of it is removed, the controller asks the API.
	for deployment_id in local_deployment_ids.difference(&listed_deployment_ids) {
		db_helpers::mark_deployment_deleted_in_database(&mut transaction, *deployment_id).await?;
	}

	for (deployment_id, deployment, running_details) in changed_deployments {
		db_helpers::upsert_deployment_in_database(
			&mut transaction,
			WithId::new(deployment_id, deployment),
			running_details,
		)
		.await?;
	}

	for managed_url_id in local_managed_urls
		.keys()
		.filter(|managed_url_id| !listed_managed_urls.contains_key(managed_url_id))
	{
		db_helpers::delete_managed_url_in_database(&mut transaction, *managed_url_id).await?;
	}

	for (managed_url_id, managed_url) in &listed_managed_urls {
		if local_managed_urls.get(managed_url_id) == Some(managed_url) {
			continue;
		}
		let (host, path, deployment_id, port) = managed_url;
		db_helpers::upsert_managed_url_in_database(
			&mut transaction,
			*managed_url_id,
			host,
			path,
			*deployment_id,
			*port,
		)
		.await?;
	}

	for secret_id in local_secrets
		.keys()
		.filter(|secret_id| !listed_secrets.contains_key(secret_id))
	{
		query!(
			r#"
			DELETE FROM
				secret
			WHERE
				id = $1;
			"#,
			secret_id
		)
		.execute(&mut *transaction)
		.await?;
	}

	for (secret_id, last_updated) in &listed_secrets {
		if local_secrets.get(secret_id) == Some(last_updated) {
			continue;
		}
		db_helpers::upsert_secret_in_database(&mut transaction, *secret_id, *last_updated).await?;
	}

	// The controller doesn't start on a database that has never completed a
	// resync, and this is how it knows.
	query!(
		r#"
		INSERT OR REPLACE INTO
			meta_data(id, value)
		VALUES
			('last_resync', $1);
		"#,
		OffsetDateTime::now_utc()
	)
	.execute(&mut *transaction)
	.await?;

	transaction.commit().await?;

	info!("Full resync complete");

	// Every key is queued, changed or not: each deployment is reconciled
	// against the backend, and its status sent on this connection.
	_ = reconcile_sender.send(Key::System);
	for deployment_id in local_deployment_ids.union(&listed_deployment_ids) {
		_ = reconcile_sender.send(Key::Deployment(*deployment_id));
	}

	Ok(())
}
