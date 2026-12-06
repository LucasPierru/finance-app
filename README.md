# finance-app monorepo

## Structure

- `apps/frontend`: SvelteKit frontend app
- `apps/backend`: Rust backend API (axum + sqlx)
- `packages/shared-types`: TypeScript API types generated from the backend (`npm run gen:types`)

## Commands (from repo root)

- `npm run dev:frontend`
- `npm run dev:backend`
- `npm run check:frontend`
- `npm run check:backend`
- `npm run test:backend`
- `npm run gen:types`
- `npm run build:frontend`
- `npm run build:backend`

The backend needs Rust (https://rustup.rs) and PostgreSQL (`npm run db:up`, Docker).
