# Environments, CI/CD and deployment

How code gets from a pull request to production, and how to set up, operate and roll back the
hosting. Hosting is DigitalOcean (App Platform and Managed PostgreSQL) in the Toronto region, so
personal data stays in Canada (SRS FIN-NFR-26).

## Overview

```mermaid
flowchart LR
    PR["Pull request"] -->|ci.yml| CHECK["fmt · clippy · tests<br/>type check · build"]
    MAIN["Merge to main"] -->|deploy.yml| CI2["Same CI"] --> BUILD["Build images<br/>sha-&lt;commit&gt;"] --> STG["Staging<br/>(automatic)"]
    TAG["Tag v1.2.0"] -->|deploy.yml| APPROVE{"Approval"} --> PROD["Production<br/>(same images)"]
```

| | Local | Staging | Production |
|---|---|---|---|
| Purpose | Development | Try the real deployment before users see it | Real users |
| Runs | `npm run dev:backend` / `dev:frontend` | App Platform app `runway-staging` | App Platform app `runway-production` |
| Database | Docker, port 5433 (`npm run db:up`) | Managed PostgreSQL 16 `runway-staging-db` | Managed PostgreSQL 16 `runway-production-db` |
| Plaid | `sandbox` | `sandbox` | `production` |
| Email | Codes printed to the console | Real SMTP | Real SMTP |
| Deployed | — | Every merge to `main` that passes CI | A `v*` tag, after approval |
| Secrets | `apps/backend/.env` (not committed) | App Platform, encrypted | App Platform, encrypted |

Each environment has its own secrets; never reuse one between staging and production.

## The pipeline

Three workflows in `.github/workflows/`:

### `ci.yml`: checks

Runs on every pull request, and as the first step of `deploy.yml` on `main`, so nothing is built
or deployed without passing it.

- **Backend:** `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test` against a Postgres 16
  service. The database tests apply the migrations themselves, so they also test that the
  migrations run on an empty database.
- **Frontend:** `svelte-check`, then a production build.

### `audit.yml`: known vulnerabilities

`cargo audit` and `npm audit --audit-level=high` on pull requests, on `main`, and every Monday,
which catches advisories published after the code last changed. It's separate from CI on
purpose: a new advisory shouldn't block deploying an unrelated fix. **Don't tag a release while
it's red** (FIN-NFR-22). Exceptions for advisories that don't apply go in
`apps/backend/.cargo/audit.toml`, each with its reason.

### `deploy.yml`: build and deploy

| Trigger | Jobs |
|---|---|
| Push to `main` | CI → build both images, tagged `sha-<commit>` → deploy to **staging** |
| Push a tag `v*` | Deploy that commit's images to **production**, after a required reviewer approves |
| Run manually (Actions › Deploy › Run workflow) | Redeploy any commit `main` already built, to either environment: this is the rollback |

Images are built **once**, by the `main` pipeline. Production runs the exact images staging
ran: deploying only moves the environment's tag (`staging` or `production`) to a commit's images.
A tag on a commit that never passed CI on `main` fails, because its images don't exist.

Every deployment goes through `scripts/deploy.sh`:

1. Points the environment's image tags at the commit's images (`docker buildx imagetools create`,
   no rebuild).
2. Starts an App Platform deployment and waits for it. Before the new version starts, the
   **pre-deploy job** runs `finance-backend migrate`. If a migration fails, the deployment
   stops and the previous version keeps serving.
3. Checks `/health` (which also checks the database).

### Releasing to production

1. Merge to `main` and check the change on staging.
2. Check that `audit.yml` is green.
3. Tag the commit and push the tag:
   ```bash
   git tag v1.2.0 && git push origin v1.2.0
   ```
4. Approve the **Deploy to production** job in GitHub Actions.

Versions follow `vMAJOR.MINOR.PATCH`.

### Rolling back

Actions › **Deploy** › **Run workflow**: choose the environment and paste the full SHA of the
last good commit. Its images are redeployed as they were.

A rollback doesn't undo migrations. Make migrations **backward compatible**, so the previous
version still works after they run: add columns and tables first, and remove old ones in a later
release, once no deployed version uses them. When a migration can't be undone that way, fix
forward with a new migration instead of rolling back.

## Database migrations

The schema lives in numbered files in `apps/backend/migrations/` (`NNNN_description.sql`),
embedded in the backend binary. Each runs once per database, in order, and is recorded in the
`_sqlx_migrations` table with a checksum.

- **To change the schema**, add the next file, e.g. `0004_category_rules.sql`. **Never edit a
  migration that has already run anywhere**: the checksum no longer matches and the backend
  refuses to start. Fix it with a new migration.
- **Locally**, the backend applies pending migrations when it starts. `npm run db:migrate` applies
  them without starting the server.
- **On staging and production**, the pre-deploy job applies them (the server would also do it on
  start, finding nothing left to do).
- **Tests** apply them to the scratch database before running.
- `0001_baseline.sql` is the schema as it was when migrations started being tracked
  (2026-12-06). A database created before then (from the old `sql/schema.sql` and its
  `migration-NNN` files, up to 010) is adopted automatically: the baseline is recorded as applied
  without running, then the later migrations run. A database that is missing old migrations is
  refused with a message.
- Changes to the default categories are migrations too.

## First-time setup

Done once per environment (staging first, then production). Assumes `doctl` is installed and
authenticated (`doctl auth init`).

### 1. DigitalOcean

1. **Container registry** (one for both environments):
   ```bash
   doctl registry create <registry-name>
   ```
   Then connect it to App Platform: Container Registry › Settings, or let `doctl apps create`
   offer it.
2. **Database cluster** in Toronto:
   ```bash
   doctl databases create runway-staging-db --engine pg --version 16 --region tor1 --size db-s-1vcpu-1gb
   ```
   Production: at least `db-s-1vcpu-2gb`, and consider a standby node.
3. **App:** change `domains` in `.do/staging.yaml` to the real domain, then:
   ```bash
   doctl apps create --spec .do/staging.yaml
   ```
   The first deployment fails until there's an image with the `staging` tag; the first run of the
   pipeline creates one.
4. **Secrets:** in the control panel (App › Settings › each component › Environment variables),
   replace every `change-me`. Generate each secret with `openssl rand -hex 32`: the JWT secrets
   and `PLAID_TOKEN_ENCRYPTION_SECRET`, in both the `api` service and the `migrate` job. In
   production the backend refuses to start with a secret shorter than 32 characters, so a
   forgotten placeholder stops the deployment instead of running insecurely.
   **Back up `PLAID_TOKEN_ENCRYPTION_SECRET`** in a password manager: if it's lost, every
   connected bank has to be connected again.
5. **Restrict database access:** in the database's Settings › Trusted sources, allow only the
   app.
6. **DNS:** point the domain at the app, as shown under App › Settings › Domains. HTTPS
   certificates are automatic.

### 2. GitHub

Settings › Secrets and variables › Actions:

| Where | Name | Value |
|---|---|---|
| Repository variable | `DO_REGISTRY` | The registry name |
| Environment `staging`, secret | `DIGITALOCEAN_ACCESS_TOKEN` | A DigitalOcean API token with access to the registry and the app |
| Environment `staging`, variable | `DO_APP_ID` | The ID `doctl apps list` shows for `runway-staging` |
| Environment `staging`, variable | `APP_URL` | `https://staging.<domain>` (no trailing slash) |
| Environment `production` | The same three | For `runway-production` |

On the **production** environment (Settings › Environments › production), add yourself under
**Required reviewers**, and under deployment branches and tags allow only `v*` tags.

On the `main` branch, add a protection rule that requires the CI checks to pass before merging.

## How the pieces fit at run time

- **One address per environment.** App Platform sends `/v1/*` and `/health` to the `api` service
  and everything else to the `web` service. Website and API share an origin, so the `HttpOnly`
  session cookies work for both, with no cross-site cookies.
- **Frontend configuration is read at run time**: `PUBLIC_API_BASE_URL` and `ORIGIN` are App
  Platform variables, not build-time values, so one image runs anywhere.
- **Client IP addresses:** behind App Platform, every connection comes from its load balancer.
  `CLIENT_IP_HEADER=do-connecting-ip` makes the rate limiter use the real client's address.
  Without it, every user would share one limit. Set it only behind a proxy that sets that header.
- **One API instance:** the rate limiter counts in memory (FIN-DC-07), so `instance_count` stays
  at 1 until the counters move to PostgreSQL.

## Building and running the images locally

```bash
docker build -t runway-backend apps/backend
docker build -f apps/frontend/Dockerfile -t runway-frontend .   # from the repository root

docker run --rm -e DATABASE_URL=... -e JWT_ACCESS_SECRET=... ... runway-backend migrate
docker run --rm -p 4000:4000 -e DATABASE_URL=... ... runway-backend
docker run --rm -p 3000:3000 -e PUBLIC_API_BASE_URL=http://localhost:4000 -e ORIGIN=http://localhost:3000 runway-frontend
```

Inside a container, the database on your machine is `host.docker.internal:5433`.

## Still to do

These operations requirements from the SRS aren't covered yet:

- **Backups kept 30 days, away from the server (FIN-NFR-11).** Managed PostgreSQL keeps daily
  backups and point-in-time recovery for a few days only. Add a nightly `pg_dump` to Canadian
  object storage, and test a restore before launch.
- **Uptime monitor (FIN-NFR-14).** Add a DigitalOcean uptime check on `<APP_URL>/health` with an
  email alert.
- **Security headers and HSTS (FIN-NFR-21).** App Platform serves HTTPS only; the headers still
  need adding.
- **Coverage report (FIN-NFR-32).**
- **SvelteKit 3.** `npm audit` reports high-severity advisories that are fixed only in
  SvelteKit 3 (a major upgrade), so `audit.yml` stays red until then.
