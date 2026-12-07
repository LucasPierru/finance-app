import { defineEnvVars } from '@sveltejs/kit/env';

// Read when the server starts (not inlined at build), so one image serves staging and production.
// Optional: src/lib/requests/api.ts falls back to http://localhost:4000.
export const variables = defineEnvVars({
	PUBLIC_API_BASE_URL: { public: true, schema: (input) => input }
});
