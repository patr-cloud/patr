# frontend/CLAUDE.md

The Patr dashboard. **SolidJS + SolidStart (vinxi)** — _not Leptos_ (README/ARCHITECTURE historically said Leptos; that's fixed, but ignore any Leptos references you find). See root `CLAUDE.md` for workspace-wide rules.

## Stack

SolidJS 1.9, SolidStart/vinxi (Vite), TanStack Solid Router (file-based routing) + Solid Query (server state), TailwindCSS v4, chart.js. pnpm (pinned `11.1.1`), Node ≥22. SSR is on by default — keep it. It doesn't render pages yet, though: nothing loads the router on the server, so every route is sent as an empty `#app`, and its guards and queries run in the browser. What does run there is `src/middleware.ts` (renews an expired login) and the providers in `app.tsx`. Rendering pages there is still the goal, so keep code safe for it: modules already load on the server, so `window`, `document` and `CSS` need an `isServer` check outside effects and handlers. Once pages do render there they'll hold workspace data, and need `Cache-Control: private, no-store`.

## secretlint is pinned — never bump it without a source audit

Every value a user types into the deployment environment-variable editor runs through `@secretlint/core` + `@secretlint/secretlint-rule-preset-recommend` in their browser (`src/utils/secret-lint.ts`). A compromised release would see every secret our users ever enter, so:

- Both are pinned to an **exact** version (`13.0.5` — no `^`/`~`). Keep it that way. So is `@secretlint/profiler`, a direct dependency only so `secret-lint.ts` can switch its default-on timing off; bump it in lockstep with core.
- The rest of the tree is pinned too: `@secretlint/core` pins `@secretlint/profiler` and `@secretlint/types` exactly itself, and scoped `overrides` in `pnpm-workspace.yaml` pin `debug`, `ms`, `structured-source` and `boundary`, which core only declares by range. After editing those overrides, run `pnpm install --lockfile-only --config.optimistic-repeat-install=false` — the repeat-install fast path skips override changes and leaves them out of the lockfile.
- **No version change to any package in that tree, ever, without an explicit audit** of the new version's published source — all of it, including the whole bundled preset — plus its whole dependency tree, a check that the tarball matches the lockfile integrity, and the `node:*` import constraints in `src/utils/node-shims/path.ts`. That applies to automated bumps and to anything that pulls a new version in transitively.
- A new version also has to be **at least 2 months old**, and its trust evidence can't be weaker than the release it replaces — e.g. the `@secretlint/*` packages ship signed provenance from secretlint's CI, so a release without it is a red flag, not a bump. pnpm's `minimumReleaseAge`/`trustPolicy` can't be scoped to just this tree (their exclude lists don't support "everything except"), so these are checked by hand as part of the audit.

## Structure

- `src/routes/` — file-based routes. `_logged-in/` is auth-guarded (`beforeLoad` redirect); route-local components go in a `-components/` subdir (the `-` prefix excludes them from routing); a trailing `_` opts out of layout nesting.
  - **There is no `/onboard` route.** When a user has no workspace, `_workspaced.tsx` renders `<NoWorkspace />` (their pending invites and, on cloud, the create-workspace form) inline in the content area instead of redirecting — don't reintroduce a redirect (it raced the workspace query and hung). Non-workspaced pages like `profile/` sit directly under `_logged-in/`.
- `src/components/` — components that more than one page uses, or that any page could, such as `Radio`. They're exported through the `components/index.tsx` barrel.
  - **One that belongs to a single page goes in that route's `-components/`,** and one that a few routes share in the `-components/` of the folder above them (`workspace/-components/access-row.tsx`).
  - **A cloud-only component stays in `src/components/`** even if one page uses it, like the form in `no-workspace/`. SolidStart ships every file under `src/routes/` as a chunk of its own, so the self-hosted build would include it.
  - **Files that only work together share a folder,** named after what the rest of the app imports: `binding-rows/index.tsx`, with `row.tsx` and `scope-picker.tsx` next to it.
- `src/hooks/` — `state-hooks.tsx` (auth/workspace context), `actions.tsx` (async action wrappers), `query-keys.ts` (centralized query-key factories), `hooks/fetch/*` (one file per domain).
- `src/bindings/` — **generated** from Rust `models` via ts-rs. Only `index.ts` + `.gitkeep` are committed; the rest is gitignored.
- Path alias `~/*` → `./src/*`.

## Imports

- **Import with `~/`, never `./` or `../`.** The one exception is a file inside the same route folder: `./-components/info`. ESLint checks this.
- **Import components from `~/components`,** not from their own files. Inside `src/components/` and `src/hooks/` it's the other way round (`~/components/button`), because the barrel imports those files itself. `metric-card` isn't in the barrel, as it would bring Chart.js along.

## Generated files — never hand-edit

- `src/routeTree.gen.ts` (regenerated by `tsr generate`, run as part of `pnpm typecheck`/`build`).
- `src/bindings/*` — regenerate with `just bindings` (from repo root) after changing `models`. Stale bindings = CI failure.

## Conventions

- **Prettier: tabs**, tabWidth 4, printWidth 120, double quotes, semicolons, `trailingComma "es5"`. Lint via **`pnpm lint:check`** / `pnpm lint` (fix) — never invoke eslint directly.
- Props typed `MaybeAccessor<T>`; **never destructure props** (breaks reactivity — eslint `solid/no-destructure`); defaults via `mergeProps()`.
- **Styling is encapsulated in components** — callers pass semantic props (`color`, `variant`), not Tailwind classes. If you're copying Tailwind classes between call sites, make a component. Design tokens live in the `@theme {}` block in `src/app.css` (Tailwind v4, no config file).
- Reuse existing primitives before making new ones: `Button`, `IconButton`, `Input`, `FieldError`, `Table<T>`, `ClickableRow`/`ClickableCard`, `Modal`/`DeleteModal`, `PageContainer`, `LoadingState`, `ListSkeleton`, `ErrorState`, `Toast`, `Tooltip`, `StatusChip`, etc.
- Data: cookie auth (`credentials: "include"` — don't attach bearer tokens manually). `httpRequest<T>` (`utils/http-request.ts`) returns a discriminated `FetchResult<T>` and handles 401 refresh + SSR cookie forwarding. It takes a path (`/api/...`) and puts `API_URL` (`utils/env.ts`) in front: empty in the browser, because the dashboard is served from the origin that serves `/api`, and the `API_URL` env on the dashboard's server, read when it runs. Never put an address into the build: one image has to work on any domain. Queries use `createQuery` and `createInfiniteQuery` from **`~/hooks/create-query`**, not Solid Query's, + a key from `query-keys.ts`. Theirs suspends on every refetch after mounting with cached data, so `Suspense` takes the page out of the DOM and puts it back, which drops the focus and replays animations. Mutations use the wrappers in `hooks/actions.tsx`. List filters go in the query string as `search[<field>]=` with literal brackets, named after the field in the endpoint's request query in `models`. A wrong param name doesn't error, it just stops filtering.
- **A form that edits something saved uses `createDraft`** (`hooks/draft.ts`), never an effect that copies the query's data into signals: queries return new objects on every refetch, so that wipes the edit when the tab regains focus. Its `key` says what the edit belongs to and must include the workspace, because switching workspaces doesn't navigate or warn.
- **A new resource type** needs entries in `ResourceTypes` (`utils/types.ts`), in `resourceActionMap`, `workspaceScopedActions`, `resourceTypes` and `RESOURCE_LIST_ENDPOINTS` (`utils/func.ts`), and in `extractItems` (`hooks/fetch/resources.tsx`). The build only checks the two `Record`-keyed maps. If the type is missing from `resourceTypes`, `useUserPermissionsQuery` drops it, which hides its UI from everyone but the owner, with no error.
- **Hide an action from someone who can't use it** with `useIsAllowed` or `useGetPermissions`, passing the resource's ID; without one, `useIsAllowed` only asks whether they can do it to anything at all. The action names in `resourceActionMap` have to match `Permission` in `models`: a name that doesn't match hides the action from everyone but the owner, with no error. `e2e/specs/rbac/gating.spec.ts` checks each permission against what it unlocks.
- **Keep old results while new ones load with `keepPreviousWithin`** (`hooks/query-keys.ts`), or `keepPreviousPagesWithin` for a picker's paged list, never TanStack's `keepPreviousData`: a workspace switch re-keys the query without leaving the page, so that would show the previous workspace's items.
- **A managed URL is named by the URL it serves**, the way `GetResourcesInfo` names it: `@` is the bare domain, and a `/` path is left out. Build it with `managedUrlName` (`utils/func.ts`), never by joining `subDomain` and the domain inline. The managed URL list returns no `name`, so the resource picker (`useWorkspaceResourcesQuery`) takes it from `GetResourcesInfo`; a new list without a `name` needs the same.
- **Routes that put a path param into an API URL validate it in `beforeLoad`** and `throw notFound()` when it doesn't match: `requireUuidParam` (`utils/validation.ts`) for IDs. TanStack decodes `%2F`, so an unchecked param can send the request to another API path. Add new ones to `e2e/specs/navigation/route-params.spec.ts`.
- **Text in a `ClickableRow` or `ClickableCard` that people select,** such as an ID in a card, goes in an element with `data-no-open`, or tapping it opens the page.
- **`FieldError` takes `for` only when the field is wrong.** It marks the input as invalid for screen readers, so a failed request gets a `FieldError` of its own without it.
- **Paginated lists use `validateSearch: paginationSearch`** (`hooks/pagination.ts`), `placeholderData: keepPreviousWithin(queryKey.slice(0, -2))`, which leaves out the page and count, and `reconcile: mergeRows(queryKey)` (`hooks/row-merger.ts`). They keep the old rows while the next page loads and update rows in place, only within one workspace and parent. Create `mergeRows` with `createRowMerger("id")` outside the query's options, or it forgets which page it was on. Dim the old rows by passing `isPlaceholderData` to `Table`'s `stale` or to `data-stale`. Never use any of these on `useUserPermissionsQuery`. Keep search values that look like numbers as numbers: TanStack JSON-quotes number-like strings, so `"2"` lands in the URL as `?page=%222%22`.
- **Read any other search value with `searchString`** (`utils/validation.ts`) in `validateSearch`, never `as string`. TanStack parses values as JSON, so a crafted link can turn one into an object, and Solid's server renderer prints an object's `t` as raw HTML.
- **Read `query.data` inside `PageContainerBody`, or behind `isPending`.** A pending read suspends everything up to the nearest boundary. The body has one. The head and a `createMemo` in the page's component don't, so a read there blanks the whole page. A failed query doesn't throw, so a list shows `ErrorState` when `isLoadingError` is set, before its empty state.
- **Every way to log in ends in `useFinishLogin`** (`hooks/use-finish-login.ts`), which also takes the user back to an invite they arrived with (`utils/pending-invite.ts`). Logging out goes through `useLogout` (`hooks/use-logout.ts`): going to `/login` doesn't end the session.
- **The password from the sign-up form stays in memory** (`utils/pending-sign-up.ts`) until `/auth/join` takes it along with the code. Never put it in web storage, the URL or the router's history state. Both forms are laid out for password managers: a real `<form>`, the email in a visible `autocomplete="username"` field, and the values still in place when it submits.
- **Read dates from the API with `parseDate`** (`utils/func.ts`). `new Date()` can't parse their offset, and comparing an invalid date is always false.
- **`beforeLoad` has no side effects.** Hovering a link or row preloads the page, which runs it.
- `console.log` is fine — the production build strips it (`esbuild.pure`). Don't flag it as cleanup.
- **JSX whitespace: use `&nbsp;`, not `{" "}`.** Prefix unused variables with `_`.

## Cloud vs self-hosted

Build-time gating via `VITE_CLOUD_MODE` (default off; cloud CI sets `VITE_CLOUD_MODE=true`). Everything routes through `src/utils/env.ts`:

- `IS_CLOUD` — build-time boolean constant (`import.meta.env.VITE_CLOUD_MODE === "true"`).
- `DEPLOYMENT_DOMAIN` — defaults to the SaaS domain only when `IS_CLOUD`, else read from `VITE_DEPLOYMENT_DOMAIN` or stays `undefined` (UI hides domain-dependent surfaces).
- `PATR_CLOUD_REGISTRY_HOST` — the host of Patr Cloud's registry, and nothing else. Read it through `useRegistryHost` (`hooks/fetch`), which gives the registry's address in either flavour: on self-hosted that's the instance's own domain. It doesn't say whether a deployment's image is in the Patr registry. The deployment's `registryType` does (`internal`, with a `repositoryId`, or `external`, with a `registry` host and an `imageName`), so narrow on that and never compare hostnames.
- `useServerUrl` (`hooks/fetch`) — what a `patr` command takes as `--server`: nothing on cloud, `https://{baseDomain}` from `/info` on self-hosted. A command shown for a machine that may not be logged in (`patr login`, `patr runner setup reconnect`) carries it. Never build it from `window.location` or a request header: these commands are copied into a terminal along with a token, so a forged Host mustn't be able to name another server.
- `cloudOnly<T>(config)` — wraps a TanStack route options object; on self-hosted returns a stub whose `beforeLoad` throws `notFound()`, so the route 404s. Use this for cloud-only route files, not conditional imports or regex hacks.

**Tree-shaking rules** (this is the part that bites):

- `{IS_CLOUD && <Foo />}` **drops** `<Foo />` from the self-hosted bundle. `<Show when={IS_CLOUD}>` does **not** — don't use it for cloud gating. The same goes for `Presence` and `Collapse`: `{IS_CLOUD && <Presence when={…}>}`, never `<Presence when={IS_CLOUD && …}>`.
- For orphan components, gate a `lazy()` import on `IS_CLOUD` so the chunk never enters the main bundle. For event handlers, use a ternary at the definition site (`const handle = IS_CLOUD ? async () => {…} : undefined`).

Currently gated: Turnstile widget + script, "Continue with GitHub" buttons + `/login/github` `/sign-up/github` `/profile/github/callback` routes, creating workspaces (`/workspace/new`, the form on the no-workspace screen) and the workspace switcher, Profile → Connected Accounts, domain hints, and the private-tunnel note in the runner's Regenerate Token dialog. **Gotcha:** the `cfTurnstileToken` request field is `String` (not `Option`) with a `min-length` preprocess, so send `"self-hosted"` as a placeholder — the server's validation is `cfg`-gated and ignores it. Signing up, confirming it and resetting a password work in both flavours, so their submit buttons can only wait for a Turnstile token when `IS_CLOUD`.

## Motion

> Motion responds to the user; it never makes them wait. Fast in, faster out, and nothing moves that they didn't cause.

| What | In | Out | Use |
|---|---|---|---|
| Hover, input focus | 0ms | 150ms | `interactive`, `interactive-flat` (no press), `interactive-card`, plus a `hover:` class |
| Press | scale 0.97 (cards 0.985), 100ms | 100ms | same |
| Button while its action runs | label fades into a spinner, 120ms | same | `Button` with `loading` and `loadingContent` |
| Menu, dropdown, tooltip | fade + scale from its trigger, 150ms | 100ms | `<Presence kind="pop">` and a `transform-origin` |
| Dialog, toast, collapsible, inline error | 200ms | 150ms | `Modal`, `useToast`, `Collapse`, `FieldError` |
| Icon that changes | 150ms | 150ms | `IconSwap` |
| Marker that slides (tabs, sidebar), status colour | 200ms | same | `HeadTab`, `createIndicator`, `StatusChip` |
| Content that swaps (read ↔ edit) | fades in, 150ms, or rises in, 200ms | leaves at once | `animate-fade-in`, `animate-rise-in` |
| Loading → loaded | fades in, 150ms | leaves at once | `LoadingState`, which fades in its replacement by itself |
| List's skeleton → its rows | shows after 200ms, then fades off them for as long as it was there, 150–500ms | 100ms if there are none | `ListSkeleton` as the list's fallback |
| List the user edits | row opens, the rest slide, 200ms | 150ms | `MotionList` around a `<For>` over IDs |
| Page change | 150–260ms | old page leaves at once | nothing to do, see below |

- **Never animated:** typing, keyboard highlight, log lines, slider dragging, and rows changed by polling or a refetch.
- **Only transform, opacity and colour,** plus height through `Collapse`, `MotionList` and the logged out card. Movement uses `ease-out-quint`, colour uses `ease`. No hand-written `transition-*` classes where one of the above fits.
- **Reduced motion** keeps fades and stops movement. The tokens and primitives handle it. Movement you write by hand needs `motion-reduce:transition-none`, and an endless animation the class `motion-loop`.
- **`Presence`** takes one child element, `Collapse` any number. Their content is disposed as it starts to leave, keeps showing what it last rendered, and is `inert`. Spacing goes inside a `Collapse`: a parent's `gap` appears all at once.
- **A list that loads shows a `ListSkeleton`**, which takes the same `column_grids` and `headings` as its `Table`, and describes what the columns and the small screen's cards hold. Nothing may move when the rows arrive, so the two have to be equally tall: add new lists to `LISTS` in `e2e/specs/navigation/skeleton.spec.ts`, which compares them. The page's head can't grow either, so its create button shows while the list loads and only goes if the list is empty.
- **`MotionList`** items are an element with the `motion-collapse` class around one child, with their spacing inside it. Iterate over IDs and look the row up inside: an `<Index>`, or a `<For>` over rebuilt objects, animates the wrong row and loses the input's focus.
- **Page changes** are picked in `components/motion/navigation.ts` by comparing the page you leave with the one you go to. There's no list of pages to add a new one to.

  | From → to | Motion |
  |---|---|
  | One sidebar item → another | up or down, by their order in `components/sidebar/items.ts` |
  | A list ↔ one of its resources | the name moves between the two, and the rest fades |
  | Deeper in the same section, or a link into another one | in from the right |
  | Back out in the same section | in from the left |
  | Between two pages with a `data-card` (the logged out ones) | the card resizes |
  | Tabs that are routes of their own, marked `staticData: { isTab: true }` | cascade |
  | Anything else, such as login → dashboard | fade |

  - **For a resource's name to move,** set `data-morph={morphTarget(id)}` in the list and `morphId` on the heading's breadcrumb. Only the name moves; a status stays with its page. Without both it slides like any other page.
  - **A resource's page** shows the name from the list with `useCachedRow` while the details load. Buttons wait for the details, or a delete confirmation would have no name to check. Call `fadeNextPage()` before navigating away from something just deleted.
  - **Other tabs** pass `tab` to `PageContainerBody`, which cascades them in.
  - **A new logged out page** marks its card `data-card`, and the parts it shares with the others with the same `data-morph` names. `morphCard` does the same for a change within a page.
- **`solid-transition-group` is pinned to `0.3.0`** and only used inside `components/motion/`, because it supports Solid 1 only. The Solid 2 migration has to replace just those wrappers.

## Commands (from `frontend/`)

- `pnpm dev` — dev server on port 3030 (override with `PORT`). Or reach it via `cargo api`.
- `pnpm build` (self-hosted) / `VITE_CLOUD_MODE=true pnpm build` (cloud); `pnpm typecheck` (`tsr generate && tsc --noEmit`), `pnpm lint:check`, `pnpm format:check`.
- Build values come from `import.meta.env.VITE_*` (`VITE_CLOUD_MODE`, etc.); see `.env.example`. The API's address isn't one of them.

## Design

Brand palette lives in the `@theme {}` block in `src/app.css` (Tailwind v4 tokens) — use the semantic names, not raw hex:

- Primary `#f89b41` (orange); secondary `#0d0526` (darkest) → `-dark #191131` / `-medium #2e2450` / `-light #23203e`.
- Status: error `#d62b36`, warning `#fdd13a`, success `#47c96c`, info `#007bff` (each with `-dark` / `-light` variants).
