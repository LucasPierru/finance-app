# Frontend

SvelteKit 2 / Svelte 5 app, built with `adapter-node` (a Node server, also packaged as a Docker
image: see `Dockerfile` and `docs/DEPLOYMENT.md`). Architecture and conventions are in the
repository's `CLAUDE.md`.

```bash
cp .env.example .env   # PUBLIC_API_BASE_URL, the backend's address
npm install
npm run dev            # http://localhost:5173 (start the backend too: npm run dev:backend from the root)
npm run check          # svelte-check
npm run build && node build   # production server on port 3000
```

`PUBLIC_API_BASE_URL` is read when the server starts, not at build time, so the same build runs
in every environment.
