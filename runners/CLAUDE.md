# runners/CLAUDE.md

Runners reconcile Patr resources (deployments + managed URLs) onto a backend. See root `CLAUDE.md` for workspace-wide rules, and the per-crate `CLAUDE.md` in `common/` and `docker/`.

## The model

- `runners/common` is the framework; a concrete runner (docker) is a thin binary that implements the single **`RunnerExecutor`** trait (`common/src/executor.rs`) and calls `Runner::<E>::init().await?.run().await`.
- State lives in a local **SQLite** DB (desired state); the executor reports actual state; the runner reconciles. Statuses are never stored: every reconcile observes the backend and reports what it sees.
- The runner is headless: it always connects to the Patr API over WebSocket, and serves no HTTP API or UI of its own — see below.
- The runner is **its own identity**: config `apiToken` is its `patr_rn_…` runner token (Bearer to the API and WebSocket, Basic password to loki/mimir/openbao). Its permissions are fixed in the API (`api/src/models/permissions/runner.rs`): read across its workspace, `runner::{view,edit}` on itself. A new API call from the runner therefore needs `Runner` in the endpoint's `client_type` and a permission that map holds; widening the map is an access-control change. A rejected token or `RunnerAlreadyConnected` is logged with the `patr runner setup reconnect` fix and retried, never fatal.
- Architecture is **two loops joined in `Runner::run`** (`common/src/runner/`). `websocket.rs` keeps SQLite current (stream messages, plus a resync on every connect and on a timer), queues the keys they affect and sends statuses upstream. `controller.rs` is a work queue of `Key::{System, Deployment(id)}`, fed by those, by the executor's `watch` events and by a periodic sweep; it reconciles one key at a time, with per-key backoff. A managed URL isn't a key: it's a `Route`, and **only `System` writes routes**.

## Spec version

**Bump `SPEC_VERSION` (`common/src/utils/mod.rs`, `constants`) whenever a change alters the spec an executor builds for an object it manages**: a Swarm service's fields, labels, mounts or networks, a config's content, the Caddyfile, anything that ends up on the backend. A deployment is only applied again when its spec hash changes, and the hash covers its inputs (the deployment, its running details, its secrets' versions, the executor's settings) plus `SPEC_VERSION`. The executor's settings are `RunnerSettings.data`: the base settings, `serverUrl` among them, are in no hash. A code change that builds a different spec from the same inputs changes none of those, so without the bump no running deployment picks it up. The bump applies everything again on every runner, so don't do it for changes that leave the spec as it was. `the_hashed_spec_is_pinned` (`common/tests/reconcile.rs`) pins the hashed inputs and has to be updated with it.

**The runner's own services are upgraded by changing their image constant, not by a bump.** Each of them (ingress, tunnel, Alloy) folds its image into its own spec hash, so a new image updates that one service on every runner and leaves deployments alone. Anything else a service is built from that isn't a mounted config or in the runner's settings goes into its hash the same way (the tunnel's token, the containerd socket Alloy mounts).

## Adding a runner

New crate depending on `common`, implement `RunnerExecutor`, `main = Runner::<E>::init().await?.run().await`, register in workspace members. The config is always `runner.json`: a machine runs one runner, so every executor reads the same file, and its own keys are the `Settings` flattened into it. The log filter (`log_filter`, `common/src/utils/observability.rs`) takes the executor's crate from its type, so logs from other crates of yours need adding there.

Adding a new *resource type* (database, static site) means a new `Key` variant (`common/src/runner/controller.rs`): `reconcile` matches on it, the executor's `list` and `watch` return it, and its `Display`/`FromStr` are what an executor writes as the owner of what it creates (`patr.owner` in Docker).

## `runners/kubernetes` — reference only, not built

Crate name is `controller`. It predates the common-library design, does **not** depend on `common`, doesn't implement `RunnerExecutor`, and its `main` is effectively dead. It's `exclude`d from the workspace, so nothing builds it and its `workspace = true` dependency inheritance no longer resolves — it's kept purely as a reference for a future Kubernetes runner. **Don't extend it or wire it back up without rewriting it against `RunnerExecutor`.**

## Self-hosted operation

The runner's old standalone SelfHosted mode (its own auth, workspace HTTP API and embedded UI) is gone. Self-hosted operation runs the central `api` built without the `cloud` feature (`cargo build -p api --no-default-features`), with the runner as a pure executor behind it.

The runner finds that API through `serverUrl` in `runner.json`, the address the instance's dashboard is opened at (`RunnerSettings.instance`, a `models` `Instance`; left out, it is Patr Cloud). Every address the runner uses comes from it: the API and its stream (`/api`), the log, metric and secret proxies (`/loki`, `/mimir`, `/openbao`), the registry host, and the links in the ingress's error pages. For `Instance::Cloud` the log and metric addresses still come from `RunningEnvironment` and not from the instance, so a release build with `PATR_ENV=dev` pushes to localhost, and everything a cloud runner builds is what it was before the key existed. A self-hosted instance has no tunnel, so a `private` runner there logs that once on start, and its deployments aren't reachable from outside.

Both crates need the nightly toolchain (`never_type`).
