# runners/docker/CLAUDE.md

The live runner: implements `RunnerExecutor` over **Docker Swarm** via `bollard`. See `runners/CLAUDE.md` and `runners/common/CLAUDE.md` for the shared model.

## It uses Swarm services, not plain containers

- A deployment → a Swarm **service** `patr-{deployment_id}` (replicas = `min_horizontal_scale`). A stopped deployment is the same service scaled to zero with no env, so stopping keeps volumes and never waits on the secrets store.
- Config mounts, ingress routing, tunnel tokens, alloy config → Swarm **configs** (Swarm's "file into a container" mechanism).
- Volumes → named Docker **volumes** `patr-{deployment_id}-{sha256(path)[:16]}`, one per path, created explicitly so they carry the owner labels. Name is path-derived (never an ordinal) so remove-then-re-add finds the same data. **Detaching never deletes a volume** — only `deployment::delete` does, by owner label. Swarm reaps exited tasks async, so whatever is still held (400/409) is left and it returns `RequeueAfter`; never pass `force`. Volumes are node-local; all managed runners are single-node today.
- Image resolution: an internal deployment (`DeploymentRegistry::Internal`, an image in Patr's own registry) carries only a `repository_id`, so it calls the API (`GetContainerRepositoryInfo`) to resolve the name; digest-pinned when a live digest is set. The host of such an image is `models`' `CONTAINER_REGISTRY_URL`, in its path and in its pull credentials, and `deployment::observe` knows one by that prefix when it asks the registry why a pull failed. Internal pulls use `patr` / the runner's token; external registries pull anonymously.
- Secret env vars: each `EnvironmentVariableValue::Secret` is resolved at reconcile via `secrets::get_secret_value` → `openbao.patr.cloud` (OpenBao's KV v2 API behind Basic `{runner_id}:{runner token}` auth), then baked into the service env. Values are never logged or stored in SQLite. Rotation propagates without a redeploy: SQLite keeps each secret's `last_updated` (from `SecretUpdated` pushes and every resync), which is part of the spec hash of every deployment that references it, so those are applied again and Swarm rolls the new env.

## Non-obvious patterns

- **Ownership is a label.** Everything the runner creates gets `utils::object_labels(owner)`: `managed-by=patr` + `patr.owner` (`deployment/{id}` or `system`). `list`, `observe`, `delete` and the leftover sweeps all filter on it, so an object created without it is invisible: never observed, never cleaned up. Put nothing else on a container spec's labels, since a change there restarts every task.
- **Applied state is the `patr.specHash` service label.** `deployment::observe` reports it `Complete` only if the configs owned by the deployment are exactly the ones its service mounts. The runner's own services go through `utils::ensure_service`, which skips the update when the hash and mounts match; whatever one is built from that isn't settings or a mounted config has to go into its hash (the tunnel token does).
- **Content-hash config naming**: Swarm configs are immutable, so `utils::ensure_config` names them `{base}-{sha256(data)[:16]}` and reuses one with the same name and content (a name clash takes one more character of the hash). It only creates: leftovers are deleted by owner label *after* the service stops mounting them, and a config still in use (400/409) means `RequeueAfter`. Docker's config API expects base64-encoded data and bollard 0.21 does **not** encode for you — the code base64-encodes on write / decodes on read manually.
- Swarm updates use an optimistic version index: go through `utils::upsert_service`, which reads `service.version.index` and passes it back, or the update fails with "update out of sequence".
- `watch` maps Docker events to keys by **service name** (events carry no labels): `patr-{uuid}` is a deployment, and the runner's own services are listed by name in `runner.rs`. A new one has to be added there. `exec_*` events are left out because health checks run as execs.

## Ingress / exposure

Ingress is a Caddy service (`patr-ingress`), always deployed. All routes are one Caddyfile, written only by `System` (`ingress::reconcile`); a route to a stopped deployment answers 503 with the shared error page, and a managed URL whose host or path isn't safe to write is left out. `PUBLIC` publishes 80/443 with ACME (LetsEncrypt **staging** in debug, production in release); `PRIVATE` publishes nothing and runs a Cloudflare tunnel. Alloy log/metric scraping always runs. In development Alloy pushes to `host.docker.internal`, which its service maps to the bridge gateway so a Docker-in-Docker runner (the e2e suite) reaches the host. Swarm's `ContainerSpec.hosts` takes `IP hostname` (hosts(5)); the `--add-host` form `hostname:IP` is one field, and Docker silently drops it.

**Alloy mounts containerd's socket for container metrics.** When Docker keeps its images in containerd (the `overlayfs` storage driver, the default on a fresh Docker 29 install), cAdvisor inside Alloy has to ask containerd about each container; without the socket it reports no container at all and logs nothing. The socket's path differs per host (`/run/containerd/containerd.sock` with a system containerd, `/var/run/docker/containerd/containerd.sock` when Docker runs its own, as in Docker-in-Docker), so `alloy::reconcile` takes it from `docker info` (`Containerd.Address`) and mounts it at cAdvisor's default path. Docker 26 doesn't report it, so there is no mount there, and Docker 26 on the containerd store gets no container metrics. Alloy older than v1.14.0 can't read that store at all. cAdvisor only collects the metric groups the relabel rules forward (`enabled_metrics` in the generated config): its default set includes disk usage, which walks every container's whole filesystem on the containerd store. Forwarding a metric from another group means adding the group there.

## Known holes (verified)

- Paused deployments and `machine_type` are ignored. Swarm supports one healthcheck, so `liveness_probe` wins over `startup_probe`. Status comes from `deployment::observe`, first matching rule wins; only tasks made from the service's current task template count.
- **Update order depends on volumes**: `start-first` (zero-downtime) for stateless deployments, `stop-first` when volumes are present so the old task releases them before the new one mounts them.
- **`enableIpv6` (default true) must be set false** on hosts whose Swarm has no IPv6 address pool, or every task fails to get an address.

## Config / lifecycle / build

- Config `config/runner.json` (copy from `config/runner.sample.json` — the sample omits the docker-only keys, which all have serde defaults). Everything Patr-created is labelled through `utils::object_labels`.
- Config deletion **order** matters: update the service to stop mounting a config **before** deleting it, else Docker rejects "config in use". Both leftover sweeps run after the service update for that reason.
- **Build standalone**: `cargo build -p docker` — never in the same invocation as `api` (feature unification breaks it). Run with `cargo docker`.
