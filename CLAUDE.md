# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Patr is a DevOps automation platform. Rust workspace (backend, CLI, runners, Cloudflare Worker) + a SolidJS frontend + a Playwright e2e suite. Subdirectories have their own `CLAUDE.md` with details — this file is the workspace-wide baseline.

**Keep these docs current.** When a change is significant enough to invalidate something written here or in a subdirectory's `CLAUDE.md`, update that file in the same change.

**Read a directory's `CLAUDE.md` before changing its dependencies or config.** A subdirectory's `CLAUDE.md` only loads when a file in that directory is read; running `pnpm` or `cargo` there through the shell never loads it. Before a bulk `pnpm update --latest` or `cargo update`, read it and leave out every package it pins or gates on an audit (the frontend's secretlint tree, for one).

## Workspace layout

- `api/` — backend binary; serves the REST API, web dashboard, OCI registry, and log/metric proxies off one axum app.
- `cli/` — the `patr` CLI (`cargo patr`).
- `ingress/` — Cloudflare Worker (wasm32 `cdylib`) that proxies requests to the right cluster. Depends on `models`.
- `macros/` — proc macros (`declare_api_endpoint!`, `query!`, `migration`, the CLI's `#[derive(Command)]`).
- `models/` — DTOs and shared types; source of the frontend's generated TS bindings.
- `runners/{common,docker}` — deployment runners. `common` is the framework; `docker` is the live runner. `runners/kubernetes` is kept as a reference implementation only — it's excluded from the workspace and never built.
- `frontend/` — SolidJS dashboard (pnpm). `e2e/` — Playwright suite (pnpm).
- `assets/self-hosted/` — what an operator runs Patr with: `install.sh`, which sets an instance up and upgrades it, and the compose stack it downloads. It mounts the Loki and Mimir configs from `config/production/`, so a change to those reaches self-hosted instances too.
- `skills/patr/` — the skill that lets a coding agent drive the CLI. Users install it from this repo (`.claude-plugin/marketplace.json`), so it isn't a contributor skill: those are in `.claude/skills/`, each with `metadata.internal: true` so that the installers don't offer it to users.

## Cloud vs self-hosted

The same codebase builds two flavors. The **cloud** build is the public `patr.cloud` SaaS; the **self-hosted** build is what an operator runs on their own infra. Cloud-only surfaces (Cloudflare, GitHub OAuth, Turnstile, IPInfo, managed tunnels) are gated at compile/build time so self-hosted binaries never link or ship them.

- **Backend:** `cloud` Cargo feature on `api` (propagated to `models`), default-on. Self-hosted = `cargo build -p api --no-default-features`. Gating is `#[cfg(feature = "cloud")]` on items and `cfg_if!` for divergent bodies. What's gated: the `Host`-header fanout to seven subdomains (cloud) vs a single base-domain path router (self-hosted, `/api`, `/loki`, `/mimir`, `/assets`, `/openbao`, `/v2` for the registry, frontend fallback); GitHub OAuth + Turnstile in the auth routes (signing up works in both flavors); creating or deleting a workspace; the domain and managed-URL cron workers (self-hosted runs the email worker and the crons that clean up expired invites and OTPs); and the Cloudflare write paths in `runner`/`managed_url`/`deployment`. `AppConfig` fields `primary_hosted_domain`/`cloudflare`/`ipinfo`/`social_login` are cloud-only — `config/api.sample.json` is self-hosted-valid, cloud adds those blocks and changes `signUpMode`, which the sample sets to `inviteOnly`. `sign_up_mode` is in both flavors: `open` (cloud's default) or `inviteOnly` (self-hosted's default), which only lets an email with an unexpired workspace invite create an account. Secrets (workspace `secret` routes + the `openbao.` read proxy) are **not** gated: they build in both flavors, so `open_bao` is required in both and a self-hosted deploy has to run an OpenBao instance. `cf_turnstile_token` stays a plain `String` (not `Option`); the server's validation is `cfg`-gated, so self-hosted accepts any value.
- **Frontend:** `VITE_CLOUD_MODE` (default off). `pnpm build` = self-hosted bundle; `VITE_CLOUD_MODE=true pnpm build` = cloud. See `frontend/CLAUDE.md`.
- **CLI and runner:** not built per flavor. One binary talks to either, and which one is a runtime value: a `models` `Instance` (`models/src/utils/instance.rs`), which is Patr Cloud or the address a self-hosted instance's dashboard is opened at. The CLI keeps a login per server and takes the instance from `--server`/`PATR_SERVER`, or else from the only server it is logged in to, or Patr Cloud when it is logged in to none; logged in to several, a command has to be told which. The runner takes it from `serverUrl` in `runner.json`, and is Patr Cloud's when that is left out. The address of each service comes from its methods (`api()`, `dashboard()`, `loki()`, `mimir()`, `openbao()`, `assets()`, `registry()`), which mirror the two routers above, so a host or a path prefix that changes there changes in `Instance` too. A debug build's `Instance::Cloud` is the local API's debug ports. The Patr registry is at the instance's `registry()`, and a deployment says whether its image is in it with `registryType` (`internal` or `external`), never with a host: `registry.patr.cloud` means nothing on a self-hosted instance.
- **Builds:** API cloud `cargo build --release -p api --locked`; API self-hosted add `--no-default-features`; CLI `cargo build --release -p cli --locked`.
- **Images:** `publish.yml` pushes both flavours of `patrcloud/api` and `patrcloud/frontend`. The plain tags (`alpha`, `latest`, a version) are the self-hosted build; the cloud build is the same tag with `-cloud`, which is what alpha pulls. `patrcloud/cli` is one image for both.

## Build & test

- **Build/check individual packages, never `--workspace`.** The workspace build compiles `api` and `docker` in one invocation, which fails (see the next bullet), and per-package builds are also what populate the `.sqlx/` cache. Use `cargo check -p api`, `cargo build -p api`, etc.
- **`cargo build -p api` and `cargo build -p docker` must be separate invocations.** Compiling both at once unifies `common`'s features and fails to build. Run them one after the other, never `cargo build -p api -p docker`.
- **`cargo check` skips test targets.** Verify tests compile with `cargo test -p <pkg> --no-run`.
- **Clippy per-package** (`cargo clippy -p api`), not workspace-wide — other crates have pre-existing lint errors.
- Toolchain is pinned **nightly** (`rust-toolchain.toml`); plain `cargo` is already nightly — don't add `+nightly`.

## SQLx (offline)

- Builds run with **`SQLX_OFFLINE=true`** and compile against the committed `.sqlx/`. There is no committed root `.env`; when building locally without a live DB, prefix `SQLX_OFFLINE=true`.
- After changing any `query!`, regenerate the offline cache with **`just prepare`** (with `DATABASE_URL` pointing at a migrated api database). It prepares the api's two feature sets (cloud + `--no-default-features`) into one `.sqlx/` (hash-named files collapse shared queries and let feature-only ones coexist), and the runner's SQLite queries into **`runners/common/.sqlx/`**, against `target/runner.db` from `just runner-db`. The runner keeps its own cache because some of its queries are word for word the same as the api's, and a cache file is named after its SQL. Commit both caches alongside the query/schema change that prompted it, or CI/offline builds break.
- **Prepare against an empty, freshly migrated database**, never one the integration tests have filled. sqlx infers nullability through `EXPLAIN`, and test data can change a plan, so `just prepare` then fails in files nobody touched. The test stack's Postgres is on port 15432 (`api/tests/docker-compose.yaml`); its `postgis/postgis:18-3.6` image has no arm64 build, so a bare `docker run` of it needs `--platform linux/amd64`.
- **Verify an offline build from clean.** `cargo clean -p api -p common -p cli -p docker` first, or cargo reuses artifacts that were compiled against the live database and the check passes without running the macros.
- **Column types come from `sqlx.toml`** (`api/sqlx.toml`, `runners/common/sqlx.toml`): `UUID` and our Postgres enums map to `models` types in the api, and the runner maps its TEXT UUID/enum and `u16` INTEGER columns per table. Don't add inline `"col: Type"` overrides or `as _` casts for mapped types; a new runner column of one of those kinds needs a line in its `sqlx.toml`.

## Conventions

- **Tabs, not spaces**, everywhere (`.rustfmt.toml` `hard_tabs`, `max_width = 100`). Frontend and e2e also use tabs (see their `CLAUDE.md`).
- **Doc comments are near-mandatory** — `missing_docs` and `clippy::missing_docs_in_private_items` are warnings, so even private items need docs.
- **Other comments follow the neighbouring code.** Don't add a comment (in code or inline SQL) to explain a fix unless the surrounding code and its sibling files comment the same kind of thing. The explanation belongs in the commit or PR.
- **UUIDs are non-hyphenated everywhere** (DB, API, URLs, Loki and Mimir labels, so PromQL and LogQL filters too). Use the crate's own `Uuid` (`models::prelude::Uuid`), never `uuid::Uuid` directly.
- `unsafe_code` is forbidden.
- Prefer **turbofish / suffix syntax** over `let` bindings with explicit types — `.collect::<Vec<_>>()`, `.parse::<u32>()`, `0u32`, not `let x: Vec<_> = …`.
- Prefix unused variables with `_`.

## Cargo aliases (`.cargo/config.toml`)

- `cargo api` — run the backend (dashboard on `http://localhost:3001`).
- `cargo docker` — run the Docker runner.
- `cargo patr` — run the CLI.
- `cargo bindings` — raw ts-rs export (`test -p models export_bindings`). **Don't run it directly — use `just bindings`**, which runs it *and* rebuilds the `frontend/src/bindings/index.ts` barrel that ts-rs doesn't manage. **CI fails if bindings are stale.**
- `cargo new-migration <name>` — scaffold a DB migration.

## Config

Copy `config/api.sample.json` → `config/api.json` (and `config/runner.sample.json` → `config/runner.json` for the runner). Any config value is env-overridable with `PATR__SECTION__KEY` (double underscore = nesting). The runner's sample has no `serverUrl`: without one a runner is Patr Cloud's, which a debug build takes to be the local API.

## Git

- Branches: `feature/<name>`, `fix/<name>`, `refactor/<name>`.
- Flow: `develop` → `staging` → `master`. `develop` auto-deploys to alpha once the CLI's release and the images of both flavours are out (`deploy` needs `github-release` and the manifest jobs in `publish.yml`), so a failed CLI build or a failed self-hosted build holds the deploy back.
- Commits: sentence case, lazy in tone but grammatically correct; small change = one short line. No `Co-Authored-By`, no headers, no emoji.

## Area agents

Each part of Patr has an agent in `.claude/agents/` that owns it: `api`, `access-control`, `security`, `runners`, `frontend`, `cli`, `iaac`, `platform` and `user-communication`. A tenth agent, `meta`, keeps the agents, skills and `CLAUDE.md` files in sync with the code. Each area agent catches what a feature leaves out of its area, including work no diff points to, and implements its area's part of a plan.

- **Scoping is a gate in plan mode.** `/scope-feature-coverage` asks every area agent what a feature needs and folds the answers into the plan. It's expensive, so **only the user runs it**; never run it yourself. When a plan adds or changes user-facing surface (a resource, field, operation, principal or behaviour):
  - **Ask before writing the execution section,** with `AskUserQuestion`. Offer "Run `/scope-feature-coverage` now (Recommended)" and "Skip", and say why the agents matter for this feature. Mentioning it inside another message doesn't count as asking.
  - **Don't call `ExitPlanMode` until the user has answered.** If they run it, fold the results into the plan first.
  - **Scope the whole feature,** never just part of it or a later PR.
  
  Bug fixes, refactors and internal changes don't need it.
- **Plans carry everything.** A plan's execution section has:
  - a stage table giving the stage, agent and task for each piece of work;
  - where bindings get regenerated;
  - the verification commands;
  - the commits.

  A plan that names an agent for a task is the go-ahead to hand that task over without asking again. Agents work in the current checkout and never commit. They run builds and tests in the foreground with a long `timeout` (build first, so each step fits), not in the background, where they've stalled waiting on commands that had already finished.
- **Stages:**
  1. **Contract.** `api`, then `access-control`. Run `just bindings` at the end of the stage.
  2. **Consumers.** `runners` then `frontend`, since the tests of both need port 3000, and `cli` then `iaac`, since they share a crate. Those two pairs and `user-communication` run in parallel.
  3. **Cross-cutting.** `platform` (gating, config and deploy notes), then `security` (review only, unless the plan assigns a fix), then a full build and test, then `meta`.

  Agents with nothing to do in a feature drop out of their stage.
- **Deferred gaps.** What a plan defers is written into the plan, under the agent that owns it.
- **Migrations.** Every schema change goes through the `migrations` skill.
