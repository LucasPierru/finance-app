# Runway

Personal finance app: bank sync, budgets, savings goals and a wealth projection. ("Runway" is the
working name.)

## Structure

- `apps/frontend`: SvelteKit frontend app
- `apps/backend`: Rust backend API (axum + sqlx), with its database migrations in `migrations/`
- `packages/shared-types`: TypeScript API types generated from the backend (`npm run gen:types`)
- `docs/SRS.md`: requirements and their status
- `docs/DEPLOYMENT.md`: environments, CI/CD, deployment and rollback

## Getting started

Needs Rust (https://rustup.rs), Node.js 22.17 or later and Docker.

```bash
npm run db:up                         # PostgreSQL in Docker, port 5433
cp apps/backend/.env.example apps/backend/.env   # works as is; add Plaid sandbox keys for banks
npm run dev:backend                   # applies the migrations, then listens on port 4000
npm --prefix apps/frontend install
npm run dev:frontend                  # http://localhost:5173
```

Without SMTP settings, sign-in codes are printed in the backend's console.

## Commands (from repo root)

- `npm run dev:frontend`, `npm run dev:backend`
- `npm run check:frontend`, `npm run check:backend`
- `npm run test:backend` (set `TEST_DATABASE_URL` to a scratch database to include the database tests)
- `npm run gen:types`
- `npm run db:up`, `db:down`, `db:reset`, `db:migrate`
- `npm run build:frontend`, `npm run build:backend`
