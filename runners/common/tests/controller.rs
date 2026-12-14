//! The controller's loop: what queues a key, when it is reconciled, and what
//! happens when a reconcile or a sweep fails.
//!
//! The loop's timings are real, so these take seconds: a queued key waits a
//! second, a failure a second and then twice as long each time, a deployment
//! that is still deploying five seconds, and the sweep comes every thirty.

use crate::prelude::*;

/// How many times `call` was made.
fn calls(setup: &TestSetup, call: ExecutorCall) -> usize {
	setup.mock_state.call_count(|c| *c == call)
}

/// Waits until `call` has been made at least `count` times.
async fn wait_for_calls(setup: &TestSetup, call: ExecutorCall, count: usize, timeout: Duration) {
	let mock = setup.mock_state.clone();
	let expected = call.clone();
	periodic_check(
		move || mock.call_count(|c| *c == expected) >= count,
		timeout,
	)
	.await;
	assert!(calls(setup, call) >= count);
}

/// Waits until the controller sends `status` for a deployment, and returns
/// every status it sent before that.
async fn wait_for_status(
	controller: &mut Controller,
	id: Uuid,
	status: ObservedDeploymentStatus,
	timeout: Duration,
) -> Vec<(Uuid, ObservedDeploymentStatus)> {
	let mut earlier = Vec::new();
	tokio::time::timeout(timeout, async {
		loop {
			let sent = controller
				.statuses
				.recv()
				.await
				.expect("the controller stopped");
			if sent == (id, status) {
				return;
			}
			earlier.push(sent);
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{status} wasn't sent for {id} within {timeout:?}"));
	earlier
}

/// A restart applies nothing. The controller keeps nothing in memory that it
/// needs: a new one finds every deployment already applied with its spec hash,
/// and only reports what it observes.
#[tokio::test]
async fn a_restart_applies_nothing() {
	let setup = setup().await;
	let running = setup.create_test_deployment().await;
	let stopped = Uuid::new_v4();
	let (deployment, details) = test_deployment(setup.config.runner_id);
	setup
		.upsert_deployment(
			stopped,
			Deployment {
				should_run: false,
				..deployment
			},
			details,
		)
		.await;

	let mut controller = setup.spawn_controller();
	wait_for_status(
		&mut controller,
		running,
		ObservedDeploymentStatus::Running,
		Duration::from_secs(10),
	)
	.await;
	wait_for_calls(
		&setup,
		ExecutorCall::Observe(stopped),
		2,
		Duration::from_secs(10),
	)
	.await;
	controller.handle.abort();
	_ = controller.handle.await;
	let applied = setup
		.mock_state
		.call_count(|c| matches!(c, ExecutorCall::Upsert(_)));
	assert_eq!(applied, 2);
	let system = calls(&setup, ExecutorCall::ReconcileSystem);

	let mut controller = setup.spawn_controller();
	let mut sent = wait_for_status(
		&mut controller,
		running,
		ObservedDeploymentStatus::Running,
		Duration::from_secs(5),
	)
	.await;
	wait_for_calls(
		&setup,
		ExecutorCall::ReconcileSystem,
		system + 1,
		Duration::from_secs(5),
	)
	.await;
	wait_for_calls(
		&setup,
		ExecutorCall::Observe(stopped),
		3,
		Duration::from_secs(5),
	)
	.await;
	tokio::time::sleep(Duration::from_millis(500)).await;

	assert_eq!(
		setup
			.mock_state
			.call_count(|c| matches!(c, ExecutorCall::Upsert(_) | ExecutorCall::Delete(_))),
		applied
	);
	// The stopped one is reported again too, and nothing reads as deploying.
	sent.extend(controller.sent_statuses());
	assert_eq!(sent, [(stopped, ObservedDeploymentStatus::Stopped)]);
}

/// A backend event reconciles the key it names and nothing else, and a burst
/// of them is one reconcile.
#[tokio::test]
async fn an_event_reconciles_only_its_key() {
	let setup = setup().await;
	let named = setup.create_test_deployment().await;
	let other = setup.create_test_deployment().await;
	let mut controller = setup.spawn_controller();
	for id in [named, other] {
		wait_for_calls(
			&setup,
			ExecutorCall::Observe(id),
			2,
			Duration::from_secs(10),
		)
		.await;
	}
	tokio::time::sleep(Duration::from_millis(300)).await;
	let observed_named = calls(&setup, ExecutorCall::Observe(named));
	let observed_other = calls(&setup, ExecutorCall::Observe(other));
	let system = calls(&setup, ExecutorCall::ReconcileSystem);
	controller.sent_statuses();

	for _ in 0..10 {
		setup.mock_state.emit(Key::Deployment(named));
	}
	wait_for_calls(
		&setup,
		ExecutorCall::Observe(named),
		observed_named + 1,
		Duration::from_secs(3),
	)
	.await;
	tokio::time::sleep(Duration::from_millis(1500)).await;

	assert_eq!(
		calls(&setup, ExecutorCall::Observe(named)),
		observed_named + 1
	);
	assert_eq!(calls(&setup, ExecutorCall::Observe(other)), observed_other);
	assert_eq!(calls(&setup, ExecutorCall::ReconcileSystem), system);
	assert_eq!(
		controller.sent_statuses(),
		[(named, ObservedDeploymentStatus::Running)]
	);

	// The runner's own objects are a key like any other.
	setup.mock_state.emit(Key::System);
	wait_for_calls(
		&setup,
		ExecutorCall::ReconcileSystem,
		system + 1,
		Duration::from_secs(3),
	)
	.await;
	tokio::time::sleep(Duration::from_millis(500)).await;
	assert_eq!(
		calls(&setup, ExecutorCall::Observe(named)),
		observed_named + 1
	);
	assert_eq!(calls(&setup, ExecutorCall::Observe(other)), observed_other);
}

/// A key that is backing off keeps its time when the backend reports an event
/// for it, since its own failed apply may be what caused the event. A change
/// from upstream starts its backoff over.
#[tokio::test]
async fn an_event_doesnt_cut_a_backoff_short_and_an_upstream_change_does() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup
		.mock_state
		.script(ExecutorCall::Upsert(id), [Outcome::Fail; 10]);
	let mut controller = setup.spawn_controller();

	// It fails at once, then after 1s, 2s and 4s. The next try is 8s away.
	wait_for_calls(&setup, ExecutorCall::Upsert(id), 4, Duration::from_secs(12)).await;
	tokio::time::sleep(Duration::from_millis(200)).await;

	// An event that wasn't backing off would be reconciled within a second.
	setup.mock_state.emit(Key::Deployment(id));
	tokio::time::sleep(Duration::from_millis(2500)).await;
	assert_eq!(calls(&setup, ExecutorCall::Upsert(id)), 4);

	// The backoff still has about 5s to go, and this is reconciled in one.
	controller.sent_statuses();
	controller.keys.send(Key::Deployment(id)).unwrap();
	wait_for_calls(&setup, ExecutorCall::Upsert(id), 5, Duration::from_secs(3)).await;

	// Its failures in a row start over too: this one is the first again, so
	// it isn't reported, and it is retried after a second.
	tokio::time::sleep(Duration::from_millis(300)).await;
	assert_eq!(controller.sent_statuses(), []);
	wait_for_calls(
		&setup,
		ExecutorCall::Upsert(id),
		6,
		Duration::from_millis(2500),
	)
	.await;
}

/// A deployment that reads as deploying is looked at again within seconds,
/// with no event and long before the sweep: the backend may report nothing
/// when a workload fails to start.
#[tokio::test]
async fn a_deploying_deployment_is_looked_at_again() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup
		.mock_state
		.statuses
		.lock()
		.unwrap()
		.insert(id, ObservedDeploymentStatus::Deploying);
	let mut controller = setup.spawn_controller();

	// Once when it is applied, and again when it is looked at.
	for _ in 0..2 {
		wait_for_status(
			&mut controller,
			id,
			ObservedDeploymentStatus::Deploying,
			Duration::from_secs(8),
		)
		.await;
	}

	// No event reports this, as when an image fails to pull.
	setup
		.mock_state
		.statuses
		.lock()
		.unwrap()
		.insert(id, ObservedDeploymentStatus::ImagePullFailed);

	wait_for_status(
		&mut controller,
		id,
		ObservedDeploymentStatus::ImagePullFailed,
		Duration::from_secs(8),
	)
	.await;
	assert_eq!(calls(&setup, ExecutorCall::List), 1);
}

/// One failed reconcile reports nothing and is retried. The second in a row
/// reports the deployment as errored. A success clears the count, so the next
/// failure is silent again.
#[tokio::test]
async fn one_failure_is_silent_and_the_second_in_a_row_is_reported() {
	let setup = setup().await;
	let id = Uuid::new_v4();
	let (mut deployment, details) = test_deployment(setup.config.runner_id);
	setup
		.upsert_deployment(id, deployment.clone(), details.clone())
		.await;
	setup
		.mock_state
		.script(ExecutorCall::Upsert(id), [Outcome::Fail; 2]);
	let mut controller = setup.spawn_controller();

	wait_for_calls(&setup, ExecutorCall::Upsert(id), 1, Duration::from_secs(3)).await;
	tokio::time::sleep(Duration::from_millis(300)).await;
	assert_eq!(controller.sent_statuses(), []);

	// The retry fails too, and that is reported.
	let earlier = wait_for_status(
		&mut controller,
		id,
		ObservedDeploymentStatus::Errored,
		Duration::from_secs(3),
	)
	.await;
	assert_eq!(earlier, []);
	assert_eq!(calls(&setup, ExecutorCall::Upsert(id)), 2);

	// The third try succeeds.
	let earlier = wait_for_status(
		&mut controller,
		id,
		ObservedDeploymentStatus::Running,
		Duration::from_secs(12),
	)
	.await;
	assert_eq!(earlier, []);
	assert_eq!(calls(&setup, ExecutorCall::Upsert(id)), 3);

	// A new spec fails once, and then applies: nothing is reported as errored.
	deployment.image_tag = "v2".to_string();
	setup.upsert_deployment(id, deployment, details).await;
	setup
		.mock_state
		.script(ExecutorCall::Upsert(id), [Outcome::Fail]);
	controller.keys.send(Key::Deployment(id)).unwrap();
	let earlier = wait_for_status(
		&mut controller,
		id,
		ObservedDeploymentStatus::Running,
		Duration::from_secs(5),
	)
	.await;
	assert_eq!(earlier, []);
	assert_eq!(calls(&setup, ExecutorCall::Upsert(id)), 5);
}

/// The sweep queues every key that isn't queued already. A key that is
/// waiting, or backing off, keeps its own time.
#[tokio::test]
async fn the_sweep_leaves_waiting_and_backed_off_keys_alone() {
	let setup = setup().await;
	let settled = setup.create_test_deployment().await;
	let waiting = setup.create_test_deployment().await;
	// Applying it leaves something to wait for, long past the next sweep.
	setup.mock_state.script(
		ExecutorCall::Upsert(waiting),
		[Outcome::Pending(Duration::from_secs(50))],
	);
	let started = std::time::Instant::now();
	let controller = setup.spawn_controller();
	// Before its apply, right after it, and when it is looked at again.
	wait_for_calls(
		&setup,
		ExecutorCall::Observe(settled),
		3,
		Duration::from_secs(10),
	)
	.await;

	// One that starts failing 10s in: at once, then after 1s, 2s, 4s and 8s.
	// By the sweep at 30s it has failed five times, and its next try is at 41s.
	tokio::time::sleep(Duration::from_secs(9).saturating_sub(started.elapsed())).await;
	let failing = setup.create_test_deployment().await;
	setup
		.mock_state
		.script(ExecutorCall::Upsert(failing), [Outcome::Fail; 10]);
	controller.keys.send(Key::Deployment(failing)).unwrap();

	// The second sweep, half a minute after the first.
	wait_for_calls(&setup, ExecutorCall::List, 2, Duration::from_secs(35)).await;
	wait_for_calls(
		&setup,
		ExecutorCall::Observe(settled),
		4,
		Duration::from_secs(3),
	)
	.await;
	tokio::time::sleep(Duration::from_secs(2)).await;

	// Before its one apply and right after it, and not again.
	assert_eq!(calls(&setup, ExecutorCall::Observe(waiting)), 2);
	assert_eq!(calls(&setup, ExecutorCall::Upsert(failing)), 5);
	assert_eq!(calls(&setup, ExecutorCall::Observe(settled)), 4);
}

/// A sweep that can't list what to reconcile acts on nothing, reconnects to
/// the backend, and comes again sooner.
#[tokio::test]
async fn a_failed_sweep_acts_on_nothing_and_is_retried() {
	let setup = setup().await;
	let id = setup.create_test_deployment().await;
	setup.mock_state.script(ExecutorCall::List, [Outcome::Fail]);
	let _controller = setup.spawn_controller();

	wait_for_calls(&setup, ExecutorCall::List, 1, Duration::from_secs(3)).await;
	tokio::time::sleep(Duration::from_secs(1)).await;
	assert_eq!(
		*setup.mock_state.calls.lock().unwrap(),
		[ExecutorCall::List, ExecutorCall::Initialize]
	);

	// Two seconds after the first, rather than thirty.
	wait_for_calls(&setup, ExecutorCall::Upsert(id), 1, Duration::from_secs(3)).await;
	assert_eq!(calls(&setup, ExecutorCall::List), 2);
}

/// Five sweeps in a row that can't list what to reconcile end the controller
/// with the error, having acted on nothing.
#[tokio::test]
async fn five_failed_sweeps_in_a_row_end_the_controller() {
	let setup = setup().await;
	setup.create_test_deployment().await;
	setup.mock_state.hold(Uuid::new_v4());
	setup
		.mock_state
		.script(ExecutorCall::List, [Outcome::Fail; 5]);
	let controller = setup.spawn_controller();

	// They come 2s, 4s, 8s and 16s apart.
	let result = tokio::time::timeout(Duration::from_secs(40), controller.handle)
		.await
		.expect("the controller didn't end")
		.unwrap();

	assert!(matches!(result, Err(RunnerError::HostError(_))));
	assert_eq!(calls(&setup, ExecutorCall::List), 5);
	// It reconnected after each failure but the last.
	assert_eq!(calls(&setup, ExecutorCall::Initialize), 4);
	assert!(
		!setup
			.mock_state
			.has_call(|c| !matches!(c, ExecutorCall::List | ExecutorCall::Initialize))
	);
}

/// The backend's event stream only ends once it has given up reconnecting,
/// and the controller ends with it.
#[tokio::test]
async fn the_controller_ends_when_the_event_stream_does() {
	let setup = setup().await;
	let controller = setup.spawn_controller();
	let mock = setup.mock_state.clone();
	periodic_check(
		move || !mock.watchers.lock().unwrap().is_empty(),
		Duration::from_secs(3),
	)
	.await;

	setup.mock_state.watchers.lock().unwrap().clear();

	let result = tokio::time::timeout(Duration::from_secs(3), controller.handle)
		.await
		.expect("the controller didn't end")
		.unwrap();
	assert!(matches!(result, Err(RunnerError::HostError(_))));
}
