//! `patr deployment update`, with what to change given by flags.

use std::{collections::BTreeMap, io::Write};

use models::api::workspace::{ResourceInfo, secret::*};
use tempfile::NamedTempFile;
use time::OffsetDateTime;

use super::*;
use crate::{
	apply::mount_deployment_update,
	terminal::{Key, Terminal},
};

/// A secret a variable can be set from.
const SECRET_NAME: &str = "db-password";
/// The ID of [`SECRET_NAME`].
const SECRET_ID: &str = "00000000000000000000000000000011";
/// The ID of a runner the deployment can be moved to.
const OTHER_RUNNER: &str = "00000000000000000000000000000012";

/// What the deployment runs as before an update, unless a test says
/// otherwise.
fn current() -> DeploymentRunningDetails {
	DeploymentRunningDetails {
		deploy_on_push: false,
		min_horizontal_scale: 1,
		max_horizontal_scale: 3,
		ports: BTreeMap::from([(StringifiedU16::new(8080), ExposedPortType::Http)]),
		environment_variables: BTreeMap::from([
			(
				"MODE".to_string(),
				EnvironmentVariableValue::String("prod".to_string()),
			),
			(
				"OLD".to_string(),
				EnvironmentVariableValue::String("on-its-way-out".to_string()),
			),
		]),
		startup_probe: None,
		liveness_probe: Some(DeploymentProbe {
			port: 8080,
			path: "/health".to_string(),
		}),
		config_mounts: BTreeMap::from([(
			"/etc/app.conf".to_string(),
			Base64String::from(b"key = 1\n".as_slice()),
		)]),
		volumes: BTreeMap::new(),
	}
}

/// [`current`] with a volume, which a move to another runner would lose.
fn current_with_a_volume() -> DeploymentRunningDetails {
	DeploymentRunningDetails {
		volumes: BTreeMap::from([("/data".to_string(), VolumeConfig {})]),
		..current()
	}
}

/// A temp file holding `contents`.
fn file(contents: &[u8]) -> NamedTempFile {
	let mut file = NamedTempFile::new().expect("failed to create a temp file");

	file.write_all(contents)
		.expect("failed to write the temp file");

	file
}

/// Mount [`DEPLOYMENT_NAME`] running as `details`, the call that updates it,
/// the secret a variable can be set from, and the name of its runner.
async fn mount(details: DeploymentRunningDetails) -> &'static MockServer {
	let ids = Ids::new();
	let server = setup::reset().await;
	let deployment = WithId::new(
		ids.deployment,
		external_deployment(DEPLOYMENT_NAME, ids.runner, ids.machine_type, "1.27"),
	);

	mount_deployment_list(server, ids.workspace, vec![deployment.clone()]).await;
	mount_deployment_info(server, ids.workspace, deployment, details).await;
	mount_deployment_update(server, ids.workspace, ids.deployment).await;
	Mock::given(method("GET"))
		.and(path(format!("/workspace/{}/secret", ids.workspace)))
		.respond_with(setup::success_list(
			ListSecretsForWorkspaceResponse {
				secrets: vec![WithId::new(
					Uuid::parse_str(SECRET_ID).unwrap(),
					Secret {
						name: SECRET_NAME.to_string(),
						created: OffsetDateTime::UNIX_EPOCH,
						last_updated: OffsetDateTime::UNIX_EPOCH,
					},
				)],
			},
			1,
		))
		.mount(server)
		.await;

	let runner = ids.runner;

	setup::mount_resources_info(server, ids.workspace, move |id| {
		(id == runner).then(|| ResourceInfo {
			name: RUNNER_NAME.to_string(),
			resource_type: ResourceType::Runner,
		})
	})
	.await;

	server
}

/// The one update of [`DEPLOYMENT_NAME`] that was sent.
async fn sent(server: &MockServer) -> UpdateDeploymentRequest {
	let ids = Ids::new();

	setup::sole_body::<UpdateDeploymentRequest>(
		server,
		"PATCH",
		&format!("/workspace/{}/deployment/{}", ids.workspace, ids.deployment),
	)
	.await
}

/// Run `patr deployment update` with `args` on [`DEPLOYMENT_NAME`], which
/// runs as `details`, where it can't ask for anything. It hands back what it
/// printed and the one update it sent.
async fn update(
	details: DeploymentRunningDetails,
	args: &[&str],
) -> Result<(Output<serde_json::Value>, UpdateDeploymentRequest), AppError> {
	let server = mount(details).await;

	let output = setup::run_unattended(
		setup::state(Ids::new().workspace),
		&[&["deployment", "update", DEPLOYMENT_NAME], args].concat(),
	)
	.await?;

	Ok((output, sent(server).await))
}

/// The message of the error `update` ended with, having sent nothing.
async fn refused(details: DeploymentRunningDetails, args: &[&str]) -> String {
	let error = update(details, args)
		.await
		.expect_err("the update went through");

	setup::assert_no_writes(setup::server().await).await;

	error.to_string()
}

/// The API replaces the whole deployment, so what isn't given is sent back
/// as it is, with the machine type, which no flag sets.
#[tokio::test]
async fn changes_the_tag_and_sends_the_rest_back() {
	let ids = Ids::new();
	let (output, sent) = update(current_with_a_volume(), &["--tag", "1.28"])
		.await
		.expect("the update failed");

	assert_eq!(
		sent,
		UpdateDeploymentRequest {
			name: DEPLOYMENT_NAME.to_string(),
			image_tag: "1.28".to_string(),
			runner: ids.runner,
			machine_type: ids.machine_type,
			running_details: current_with_a_volume(),
		}
	);
	assert_eq!(
		output.text,
		format!("Updated deployment `{DEPLOYMENT_NAME}`")
	);
}

#[tokio::test]
async fn renames_the_deployment() {
	let (output, sent) = update(current(), &["-n", "renamed"])
		.await
		.expect("the update failed");

	assert_eq!(sent.name, "renamed");
	assert_eq!(sent.running_details, current());
	assert_eq!(output.text, "Updated deployment `renamed`");
}

#[tokio::test]
async fn changes_the_scale_and_checks_it_against_what_is_kept() {
	let (_, sent) = update(current(), &["--min", "2", "--max", "5"])
		.await
		.expect("the update failed");

	assert_eq!(
		(
			sent.running_details.min_horizontal_scale,
			sent.running_details.max_horizontal_scale
		),
		(2, 5)
	);
	assert_eq!(
		refused(current(), &["--min", "3", "--max", "2"]).await,
		"--max-horizontal-scale can't be less than --min-horizontal-scale"
	);
	assert_eq!(
		refused(current(), &["--min-horizontal-scale", "5"]).await,
		"the deployment would run 5 to 3 instances: --max-horizontal-scale can't be less than \
		 --min-horizontal-scale"
	);
}

#[tokio::test]
async fn sets_and_removes_ports() {
	let (_, sent) = update(
		DeploymentRunningDetails {
			liveness_probe: None,
			..current()
		},
		&["-p", "9090:http", "--remove-port", "8080"],
	)
	.await
	.expect("the update failed");

	assert_eq!(
		sent.running_details.ports,
		BTreeMap::from([(StringifiedU16::new(9090), ExposedPortType::Http)])
	);
}

#[tokio::test]
async fn sets_and_clears_a_probe() {
	let (_, sent) = update(
		current(),
		&[
			"--startup-probe-port",
			"8080",
			"--startup-probe-path",
			"/ready",
			"--clear-liveness-probe",
		],
	)
	.await
	.expect("the update failed");

	assert_eq!(
		sent.running_details.startup_probe,
		Some(DeploymentProbe {
			port: 8080,
			path: "/ready".to_string(),
		})
	);
	assert_eq!(sent.running_details.liveness_probe, None);
}

/// A probe is checked against the ports the deployment ends up with, so a
/// port a probe checks can't be taken away, and a probe can't check one that
/// isn't exposed.
#[tokio::test]
async fn refuses_a_probe_on_a_port_that_is_not_exposed() {
	assert_eq!(
		refused(current(), &["--remove-port", "8080"]).await,
		"the liveness probe checks port 8080, which isn't exposed: expose it with --port, or \
		 change the probe with --liveness-probe-port or --clear-liveness-probe"
	);
	assert_eq!(
		refused(
			current(),
			&["--startup-probe-port", "9999", "--startup-probe-path", "/"]
		)
		.await,
		"the startup probe checks port 9999, which isn't exposed: expose it with --port, or \
		 change the probe with --startup-probe-port or --clear-startup-probe"
	);
}

/// What `--env-file` holds is set first, then `--env` over it, then
/// `--env-secret`. A variable `--remove-env` names is taken away even when
/// the file holds it.
#[tokio::test]
async fn sets_variables_from_a_file_then_values_then_secrets() {
	let env_file = file(b"MODE=from-the-file\nFROM_FILE=1\nOLD=back-again\n");
	let (_, sent) = update(
		current(),
		&[
			"--env-file",
			&env_file.path().display().to_string(),
			"-e",
			"MODE=dev",
			"--env-secret",
			&format!("TOKEN={SECRET_NAME}"),
			"--remove-env",
			"OLD",
		],
	)
	.await
	.expect("the update failed");

	assert_eq!(
		sent.running_details.environment_variables,
		BTreeMap::from([
			(
				"FROM_FILE".to_string(),
				EnvironmentVariableValue::String("1".to_string()),
			),
			(
				"MODE".to_string(),
				EnvironmentVariableValue::String("dev".to_string()),
			),
			(
				"TOKEN".to_string(),
				EnvironmentVariableValue::Secret {
					from_secret: Uuid::parse_str(SECRET_ID).unwrap(),
				},
			),
		])
	);
}

#[tokio::test]
async fn refuses_a_variable_set_by_both_a_value_and_a_secret() {
	assert_eq!(
		refused(
			current(),
			&[
				"-e",
				"TOKEN=in-the-clear",
				"--env-secret",
				&format!("TOKEN={SECRET_NAME}"),
			]
		)
		.await,
		"`TOKEN` is set by both --env and --env-secret"
	);
}

/// A volume that was there keeps what it was set up with, and a config mount
/// is sent as the bytes of its file.
#[tokio::test]
async fn adds_and_removes_volumes_and_config_mounts() {
	let config = file(b"key = 2\n");
	let (_, sent) = update(
		current_with_a_volume(),
		&[
			"--volume",
			"/cache",
			"--config-mount",
			&format!("/etc/new.conf={}", config.path().display()),
			"--remove-config-mount",
			"/etc/app.conf",
		],
	)
	.await
	.expect("the update failed");

	assert_eq!(
		sent.running_details.volumes.keys().collect::<Vec<_>>(),
		["/cache", "/data"]
	);
	assert_eq!(
		sent.running_details.config_mounts,
		BTreeMap::from([(
			"/etc/new.conf".to_string(),
			Base64String::from(b"key = 2\n".as_slice()),
		)])
	);

	let (_, sent) = update(current_with_a_volume(), &["--remove-volume", "/data"])
		.await
		.expect("the update failed");

	assert!(sent.running_details.volumes.is_empty());
}

#[tokio::test]
async fn refuses_a_volume_at_a_path_that_cannot_hold_one() {
	assert_eq!(
		refused(current(), &["--volume", "data/"]).await,
		"--volume: `data/` isn't an absolute path without a trailing `/`, `.` or `..`"
	);
}

/// The runner a deployment leaves deletes its volumes, so a move that would
/// lose some is confirmed, and the deployment is read again once it is, to
/// send back what is there by then.
#[tokio::test]
async fn confirms_a_move_to_another_runner_that_would_lose_volumes() {
	let ids = Ids::new();
	let result = update(current_with_a_volume(), &["--runner", OTHER_RUNNER]).await;

	assert!(
		matches!(&result, Err(AppError::ConfirmationRequired { flag }) if flag == "-y"),
		"the deployment was moved without `-y`: {result:?}"
	);
	setup::assert_no_writes(setup::server().await).await;

	let (_, sent) = update(current_with_a_volume(), &["--runner", OTHER_RUNNER, "-y"])
		.await
		.expect("the update failed");

	assert_eq!(sent.runner.to_string(), OTHER_RUNNER);
	assert_eq!(status_reads(setup::server().await, &ids).await, 2);
}

#[tokio::test]
async fn moves_a_deployment_without_volumes_unasked() {
	let ids = Ids::new();
	let (_, sent) = update(current(), &["--runner", OTHER_RUNNER])
		.await
		.expect("the update failed");

	assert_eq!(sent.runner.to_string(), OTHER_RUNNER);
	assert_eq!(status_reads(setup::server().await, &ids).await, 1);
}

#[tokio::test]
async fn refuses_deploy_on_push_for_an_image_outside_the_patr_registry() {
	assert_eq!(
		refused(current(), &["--deploy-on-push"]).await,
		"Only Patr's in-build registry (registry.patr.cloud) supports --deploy-on-push"
	);
}

#[tokio::test]
async fn needs_something_to_change() {
	assert_eq!(
		refused(current(), &[]).await,
		"nothing to update: pass at least one flag"
	);
}

/// On a terminal, a deployment given with nothing to change is edited on a
/// list of its parts: one is picked and asked for with what it holds now,
/// and `Save` sends the deployment with that change in it.
#[tokio::test]
async fn edits_a_part_and_saves_on_a_terminal() {
	let ids = Ids::new();
	let server = mount(current()).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["deployment", "update", DEPLOYMENT_NAME],
	);
	let shown = terminal
		.sees("What do you want to change?")
		.sees(&format!("Runner: {RUNNER_NAME}"))
		.sees("Cancel")
		.presses(Key::Down)
		.presses(Key::Enter)
		.sees("? Tag")
		.answers(".1")
		.sees("Tag: 1.27.1 (changed)")
		.presses(Key::Down)
		.presses(Key::Down)
		.presses(Key::Down)
		.presses(Key::Down)
		.presses(Key::Down)
		.presses(Key::Enter)
		.ends();

	assert_eq!(
		sent(server).await,
		UpdateDeploymentRequest {
			name: DEPLOYMENT_NAME.to_string(),
			image_tag: "1.27.1".to_string(),
			runner: ids.runner,
			machine_type: ids.machine_type,
			running_details: current(),
		}
	);
	assert!(
		shown.contains(&format!("Updated deployment `{DEPLOYMENT_NAME}`")),
		"{shown}"
	);
}

#[tokio::test]
async fn cancel_sends_nothing_on_a_terminal() {
	let ids = Ids::new();
	let server = mount(current()).await;

	let mut terminal = Terminal::run(
		setup::state(ids.workspace),
		&["deployment", "update", DEPLOYMENT_NAME],
	);

	terminal.sees("What do you want to change?").sees("Cancel");
	for _ in 0..7 {
		terminal.presses(Key::Down);
	}

	let shown = terminal.presses(Key::Enter).ends();

	assert!(shown.contains("Aborted."), "{shown}");
	setup::assert_no_writes(server).await;
}
