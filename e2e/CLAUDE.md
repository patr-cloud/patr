# e2e/CLAUDE.md

Playwright end-to-end suite. A **standalone pnpm project**, not part of the frontend workspace. See root `CLAUDE.md` for workspace-wide rules.

## Running

Lifecycle is driven by `just` (from `e2e/`): `just` = `install → up → test → down`.

- `just install` — pnpm install + `playwright install chromium`, **and builds the production frontend**. `just test` serves that build (`vinxi start`) behind the API's `app.` port `:3001`, so rebuild after any frontend change or the specs run against the old code.
- `just up` — `docker compose up -d --wait` (services on **offset ports**: postgres `:15432`, redis `:16379`, rustfs `:19000`, loki `:13100`, mimir `:18080` — nothing on default ports, to avoid clashing with a dev stack).
- `just test [args]` — starts node mocks + API (`:3000`) + frontend (`:13030`), then runs Playwright in three passes: the main one, `@racy` (serial), and `@invite-only` (serial, against an API restarted with `PATR__SIGN_UP_MODE=inviteOnly`).
- `just serve` / `just stop` — bring the stack up with the frontend in **dev** mode for interactive work.
- `DOCKER_VERSIONS=27 just up test`, `TEST_THREADS=4 just test`, `API_BIN=/path just test` — version matrix / parallelism / reuse a prebuilt API.
- `DASHBOARD_URL=… API_DIRECT_URL=… playwright test` — point the suite at a stack on non-default ports (e.g. when something else holds `:3000`); the corresponding `PATR__SERVER__BIND_ADDRESS` must match, and the frontend must be rebuilt with `VITE_BASE_URL` set to the new `DASHBOARD_URL`, since it's baked in at build time. The Postgres and Redis helpers follow `PATR__DATABASE__PORT` and `PATR__REDIS__PORT`, so move those with the stack.

Running `playwright test` on its own boots nothing — use `just test` (or `just serve` first). Config injected via `PATR__SECTION__KEY` env vars in the `Justfile`; `helpers/config.ts` mirrors some and must stay in sync.

## Conventions

- **Prettier: tabs**, tabWidth 4, printWidth 100, **single quotes**, `trailingComma "all"`, semicolons. Format only — no eslint here. `pnpm format` / `pnpm format:check`.
- Tests: `test.describe('feature > action [UI]', ...)`; UI flows go through the page-object helpers in `helpers/ui/*`; users are `AsyncDisposable` (`await using user = await createUserAccount(api)`).
- **URL matters**: `DASHBOARD_URL` (`:3001`, cookie auth, `/api/**` proxy) vs `API_DIRECT_URL` (`:3000`, Bearer). **API tokens must use `API_DIRECT_URL`** — the proxy 400s on Bearer.
- Two auth paths: programmatic `loginAs(context, user, {...})` (fast, default) vs real UI login (only in auth specs).

## Gotchas

- **Tests run in cloud mode** (build API with default features) **for now** — they'll switch to self-hosted once that feature is fleshed out.
- **Serial by default** (`workers: 1`) — the shared dev stack (single Postgres, one API binary) breaks under concurrency. Opt into parallelism with `TEST_THREADS`. Flaky concurrency/navigation specs are tagged `@racy` and run serially in a second pass.
- **What closes stays on the page for 100–150ms** while it animates out: dialogs, menus, dropdown options, removed rows. A helper that closes one waits for `toHaveCount(0)`, or the next step can match both. Find elements by role and name, not by colour class, position or `hasText`: a busy button's text is two labels run together (`UpdateUpdating...`), but its name is right. Pick options with `pickFromDropdown` (`helpers/ui/dropdown.ts`), and hold or fail requests with `holdRequests` (`helpers/ui/requests.ts`).
- **The dev frontend's HMR breaks naive Playwright waits.** That's `just serve`. `just test` runs a production build, where `page.reload()` is fine (`deployment/environment.spec.ts` uses it). For specs that work on both: use `waitUntil: 'domcontentloaded'` (default `'load'` never fires on `_workspaced` routes), use the custom `expectUrl` helpers (not `toHaveURL` polling), and **never `page.reload()`** (it hangs — open a new tab in the same context instead). Narrow route interception to `/api/**`, not `/**`, or HMR requests starve the scheduler.
- **Nobody can sign up in an `@invite-only` test without an invite**, and `/login` and `/sign-up` look different there. Start an account with `seedWorkspaceInvite(email)` (`helpers/db.ts`), then pass that email to `createUserAccount` or `createUserWithWorkspace`.
- **The sign-up password goes to `/auth/join`**, not `/auth/sign-up`. A test that opens `/sign-up/confirm` directly has to fill in the password too; only a sign-up started in the same tab leaves it out.
- **Debug-build shortcuts**: OTP is always `000000`, Turnstile token `1x00000000000000000000AA` always passes. **Don't skip email flows** — use the debug OTP, or read the secret straight from Postgres/Redis via `helpers/db.ts` / `helpers/redis.ts`.
- **Cookie origin**: `loginAs` must set cookies on `:3001` (the API's `app.` port the SPA loads from), not `:13030`, or they aren't sent → the `_logged-in` guard bounces to `/login`.
- `@docker` suite = real Docker-in-Docker, matrix over Docker 26–29 (`--project=docker-<v>`). Needs `cargo build -p docker` first, or the harness gets ENOENT. The runner's Swarm services reach host ports only through the socat bridges in `helpers/dind.ts` (`setupRegistryBridge`), so a new host port they call needs a bridge there. Every test boots its own DinD with an empty image store, so each one pulls its images (`busybox`, `traefik/whoami`, `nginx:alpine`, and the runner's `caddy` and `grafana/alloy`) from Docker Hub unauthenticated; repeated local runs hit the pull rate limit, which fails the harness's own `docker pull` or leaves a deployment that never reaches `running`, and isn't a test bug. The suite also depends on which storage driver each version's image defaults to (`overlay2` on 26–28, `overlayfs` on 29): `deployment > metrics @docker` checks it against `DEFAULT_STORAGE_DRIVER`, so adding a Docker version to the matrix means adding its driver there.
- **Don't judge flakiness from the last run** — baseline against an average of 4–5 green runs.
