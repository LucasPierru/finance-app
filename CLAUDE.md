# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Repository structure

Monorepo with three packages:

- `apps/frontend` — SvelteKit 3 / Svelte 5 app (Vite 8, Tailwind CSS 4, shadcn-svelte/bits-ui; charts are hand-drawn SVG)
- `apps/backend` — Rust API (axum, sqlx/PostgreSQL, JWT auth, Plaid over REST, lettre for email)
- `packages/shared-types` — TypeScript API types **generated from the Rust backend**, consumed from source by the frontend

## Commands (run from repo root)

```bash
npm run dev:frontend       # start frontend dev server (port 5173)
npm run dev:backend        # cargo run (port 4000)
npm run check:frontend     # svelte-check type checking
npm run check:backend      # cargo clippy, warnings are errors
npm run test:backend       # cargo test; set TEST_DATABASE_URL to also run tests/api.rs (end-to-end) and tests/db_plaid.rs against a scratch DB (migrated automatically)
npm run gen:types          # regenerate packages/shared-types/src/index.ts from Rust
npm run build:frontend
npm run build:backend      # release binary
```

Database (Docker required): `npm run db:up`, `db:down`, `db:reset` (wipe volume), `db:migrate`. PostgreSQL maps to port 5433.

**Migrations**: the schema is the numbered files in `apps/backend/migrations/` (sqlx, embedded in the binary by `src/db.rs`), applied when the backend starts, by `finance-backend migrate`, and by the DB tests. To change the schema, add the next `NNNN_description.sql`; never edit one that has run (checksum error). Keep migrations backward compatible with the previous release (add first, remove later), since a rollback doesn't undo them. Default categories are migrations too.

**CI/CD** (details in `docs/DEPLOYMENT.md`): `ci.yml` (fmt, clippy, backend tests against Postgres, frontend check and build) runs on PRs and inside `deploy.yml`. A push to `main` builds `runway-backend`/`runway-frontend` images tagged `sha-<commit>` and deploys them to staging; a `v*` tag promotes the same images to production after approval. `audit.yml` runs `cargo audit`/`npm audit`. Hosting: DigitalOcean App Platform, Toronto, specs in `.do/`.

## Backend architecture (`apps/backend`, Rust)

Entry point `src/main.rs` (config, DB pool, server); the router is built in `src/lib.rs::app`. Routes are under `/v1/{auth,assets,budgets,goals,net-worth,plaid,settings,transactions,user}`; everything except `/v1/auth` and `/health` sits behind the `require_auth` route layer.

Layers (top → bottom):

| Layer | Path | Purpose |
|---|---|---|
| Routes | `src/routes/` | axum handlers: extract input, call a service, shape the response |
| Services | `src/services/` | Validation and business rules |
| Repositories | `src/repositories/` | SQL via sqlx (runtime-checked queries, `QueryBuilder` for dynamic filters) |

Other modules: `config.rs` (env), `error.rs` (`AppError`/`AppResult`), `extract.rs` (`CurrentUser`, `JsonBody`), `db.rs` (migrations), `jwt.rs`, `cookies.rs`, `crypto.rs` (hashing, Plaid token AES-GCM), `plaid.rs` (REST client), `mailer.rs`, `rate_limit.rs`, `models.rs` (API contract).

**Errors**: return `AppError::bad_request/unauthorized/not_found/new(status, msg)`; any other error converts via `?` into `AppError::Internal`, which is logged and returned as a generic 500. Responses are always `{ "message": ... }`.

**Auth**: passwordless email OTP. `POST /v1/auth/request-code` → `POST /v1/auth/verify-code` → access+refresh JWT pair set as `HttpOnly` cookies. Handlers take `CurrentUser`, which accepts the cookie or `Authorization: Bearer`. Refresh tokens are stored hashed; each refresh rotates them. Without SMTP settings, codes are printed to the console.

**Goals**: buffer funds and savings goals (`goals`, `goal_check_ins`) belong to the user, not to a budget plan. What each needs this month (`repositories/goals.rs::monthly_need`) comes from what was saved before this month's check-in, so answering doesn't move it; the budget takes out `budgetAmount` (the answer, else the need) for the current month only.

**Categories**: `user_id IS NULL` rows are the shared defaults; any other row is private to its user. Every category query must be scoped to the defaults plus the current user's own (see `repositories/categories.rs`, `check_usable` for ids coming from requests).

**Behind a proxy**: `CLIENT_IP_HEADER` (e.g. `do-connecting-ip`) tells the rate limiter which header holds the client IP; `rate_limit::resolve_client_ip` stores it as a `ClientIp` request extension. In production, secrets shorter than 32 characters are refused.

**Conventions**: no `unwrap`/`expect` outside tests (clippy denies them); NUMERIC columns are cast to `float8` and dates formatted with `TO_CHAR` in SQL; build output goes to `target/` (set `CARGO_TARGET_DIR` outside OneDrive to keep builds fast).

## Frontend architecture

SvelteKit file-based routing under `src/routes/`. SvelteKit config lives in the `sveltekit({...})` plugin in `vite.config.js` (there is no `svelte.config.js`). Imports from `src/lib` use the `#lib/...` subpath import with the file extension (e.g. `#lib/requests/api.ts`); `$lib` and `$app/stores` no longer exist (use `$app/state`). Each route may have:

- `+page.server.ts` — server-only `load` function; fetches data from the backend using the user's access token from `locals.auth.accessToken`
- `+page.svelte` — the page component

**Session resolution** (`src/hooks.server.ts`): runs on every request via `resolveAuthSession`, which tries the access-token cookie, then silently refreshes using the refresh token, and writes `event.locals.auth`. The root `+layout.server.ts` redirects unauthenticated users to `/login`.

**API client** (`#lib/requests/api.ts`): exports a single `api` object with `get/post/put/patch/delete` methods. Each method builds the URL from `PUBLIC_API_BASE_URL`, auto-serializes the body to JSON, and throws on error with the parsed `message` from the response. When running in the browser, `credentials: 'include'` and `cache: 'no-store'` are added automatically via `$app/env`'s `browser` flag — callers don't set these manually.

Route-specific request helpers in `#lib/requests/{auth,budget,finance,plaid,transactions}.ts` are thin wrappers:
- SSR helpers (called from `+page.server.ts`) pass `{ headers }` and use `.catch(() => null)` for null-on-failure behavior.
- Mutation helpers (called from client components/stores) just call `api.post/put/patch/delete` with a plain body object.

`httpGetAuthMe` and `httpPostAuthRefresh` in `#lib/requests/auth.ts` are the only exceptions — they call `fetch` directly to return a raw `Response` so `#lib/server/auth.ts` can inspect `Set-Cookie` headers.

**State**: Svelte stores in `#lib/stores/` hold client-side finance, auth, and banking state. Server-loaded data flows in via page `data` props; the root `+layout.svelte` loads the finance stores (`hydrateFinanceState`) whenever the layout data changes. The revenues, costs and settings stores save every change; a failed save shows a message and restores the last saved value, and if the initial load failed (`initialFinanceState: null`) saving stays off.

**Errors shown to the user**: call `notify(message)` from `#lib/stores/notifications` (rendered by `Notices.svelte` in the root layout) instead of only logging to the console.

**UI components**: shadcn-svelte primitives in `#lib/components/ui/`; feature components directly in `#lib/components/`. The app shell (sidebar, phone tab bar, nav items) is in `#lib/components/shell/`.

**Design system (redesign, direction A "Ice and ink")**: colours are tokens in `src/app.css` with two themes, Day and Night (`data-theme`, chosen in Settings or following the device, see `#lib/stores/theme.ts`). Use the semantic classes (`bg-canvas`, `bg-panel`, `text-ink`, `text-subtle`, `border-line`, `bg-data`, `bg-signal`/`text-signal-text`), never hard-coded colours. Pink (`signal`) only marks what needs attention (over budget, a bank error). Amounts are ink with a sign, not red/green: format them with `#lib/utils/money.ts`. Fonts: Space Grotesk (`font-display`) for titles and key figures, Inter for text. Page headings with a month use `shell/MonthHeader.svelte`; charts are SVG components (`overview/PaceChart`, `projection/ProjectionChart`) with HTML labels, not a chart library.

**Phones** (below `md`, with the tab bar of `shell/MobileTabBar.svelte`): follow the mobile artboards of the design canvas. The tab bar has five tabs: Budget also holds Goals (`shell/BudgetSwitch.svelte`) and Wealth holds net worth and the projection (`shell/WealthSwitch.svelte`). Choices open as bottom sheets, not dropdowns: `shell/PickerSheet.svelte` for a list (month, plan), and `app.css` turns every bits-ui select and popover into a bottom sheet and every dialog into one docked at the bottom. Inside a `Drawer` (e.g. the transaction sheets) use chips instead of a select or popover, since tapping a dropdown outside the drawer closes it. Inputs stay at 16px (no iOS zoom). The app is installable: `static/manifest.webmanifest` and icons, meta tags in `src/app.html`; `theme.ts` keeps `theme-color` in step with Day/Night.

## Shared types

`apps/backend/src/models.rs` is the single source of truth for all request/response shapes. `npm run gen:types` writes `packages/shared-types/src/index.ts` (never edit it by hand); the `typescript_bindings_are_up_to_date` test fails if it is stale. The frontend imports from `@finance-app/shared-types`.

When adding a new API contract, add the Rust type to `models.rs` and to the `export!` list there, then regenerate.

## Environment variables

Backend `apps/backend/.env` (see `src/config.rs` for the full list):

- `DATABASE_URL` — required
- `JWT_ACCESS_SECRET`, `JWT_REFRESH_SECRET`, `PLAID_TOKEN_ENCRYPTION_SECRET` (all required when `APP_ENV=production`)
- `PLAID_CLIENT_ID`, `PLAID_SECRET`, `PLAID_ENV` (`sandbox`/`development`/`production`)
- `SMTP_HOST`, `SMTP_PORT`, `SMTP_USER`, `SMTP_PASS`, `EMAIL_FROM`
- `FRONTEND_ORIGIN` (default `http://localhost:5173`)
- `CLIENT_IP_HEADER` (only behind a trusted proxy)

Frontend `.env`: `PUBLIC_API_BASE_URL` (default `http://localhost:4000`), declared in `src/env.ts` (`defineEnvVars`) and read at run time through `$app/env/public`. In production also `ORIGIN` (adapter-node; leave `paths.origin` unset in `vite.config.js` or `ORIGIN` is ignored).
