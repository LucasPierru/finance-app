# Backend Security & Quality Audit

> Generated: 2026-06-14

---

## High Priority

### 1. No CSRF Protection

**File:** `src/index.ts`

Cookies are `SameSite=Lax`, not `Strict`. All state-changing endpoints (POST/PUT/PATCH/DELETE) are vulnerable to cross-site request forgery. An attacker can trigger mutations from a third-party page while the user is logged in.

**Fix:** Switch cookies to `SameSite=Strict`, or add CSRF token middleware (e.g. `csrf` or `lusca`).

---

### 2. Timing Attack on OTP Verification

**File:** `src/services/auth.ts`

```ts
// vulnerable
loginCode.codeHash !== hashSecret(code)
```

Non-constant-time string comparison leaks whether the hash prefix matched via response-time difference.

**Fix:**

```ts
import { timingSafeEqual } from 'crypto';

const expected = Buffer.from(hashSecret(code));
const actual   = Buffer.from(loginCode.codeHash);
if (expected.length !== actual.length || !timingSafeEqual(expected, actual)) {
  throw new AppError(401, 'Invalid or expired code');
}
```

---

### 3. Weak Dev Secrets Can Leak to Production

**File:** `src/config/env.ts`

`JWT_ACCESS_SECRET` and `PLAID_TOKEN_SECRET` fall back to hardcoded dev strings if the env var is unset. If `NODE_ENV` is misconfigured in production, tokens can be forged.

**Fix:** Add a startup guard:

```ts
if (process.env.NODE_ENV === 'production') {
  const dangerousDefaults = ['dev-access-secret-change-me', 'dev-plaid-token-secret-change-me'];
  for (const val of [env.jwtAccessSecret, env.plaidTokenSecret]) {
    if (dangerousDefaults.includes(val)) throw new Error('Refusing to start: weak secret in production');
  }
}
```

---

### 4. `express.json()` Has No Size Limit

**File:** `src/index.ts`

A large JSON payload is fully parsed before any rejection, enabling memory exhaustion.

**Fix:**

```ts
app.use(express.json({ limit: '10kb' }));
```

---

### 5. SQL Injection Vector via `sortCol`

**File:** `src/repositories/plaid.ts` (~line 373)

```ts
ORDER BY ${sortCol} ${sortDirStr}
```

`sortCol` comes from `SORT_COL_MAP[filters.sortBy]`. If the map lookup returns `undefined` and falls through, unsanitized input reaches the query string.

**Fix:** Throw explicitly if the key is not in the map:

```ts
const sortCol = SORT_COL_MAP[filters.sortBy];
if (!sortCol) throw new AppError(400, 'Invalid sort field');
```

---

## Medium Priority

### 6. No Upper-Bound Validation on Numeric Inputs

**Files:** `src/services/transactions.ts`, `src/services/budget.ts`, `src/schemas/`

- Manual transaction `amount`: accepts `1e308` — causes floating-point overflow in aggregations
- Budget plan `items`: no max length — a 10,000-item payload is valid and will stress the DB
- Investment settings (`annualReturn`, `years`, etc.): accept any finite number including negatives

**Fix (examples):**

```ts
// transactions schema
amount: z.number().positive().max(1_000_000_000),

// budget plan
if (items.length > 500) throw new AppError(400, 'Too many budget items');

// settings schema
annualReturn: z.number().min(0).max(100),
years: z.number().int().min(1).max(50),
```

---

### 7. No Re-Auth Flow When Plaid Token Is Revoked

**File:** `src/services/plaid.ts`

If a user revokes bank access at their institution, sync fails with a generic 500. Plaid returns error code `ITEM_LOGIN_REQUIRED` for this case.

**Fix:** Catch the Plaid error and surface a typed response:

```ts
} catch (err: any) {
  if (err?.response?.data?.error_code === 'ITEM_LOGIN_REQUIRED') {
    // mark item as needing re-auth in DB
    await markItemNeedsReauth(itemId);
    throw new AppError(401, 'Bank connection expired. Please reconnect.');
  }
  throw err;
}
```

---

### 8. `refreshTokenTtl` / `refreshTokenTtlDays` Duplication

**File:** `src/config/env.ts`

Two separate config values represent the same concept. If they drift, tokens expire at unexpected times.

**Fix:** Keep one canonical value and derive the other:

```ts
const refreshTokenTtlDays = Number(process.env.REFRESH_TOKEN_TTL_DAYS ?? 30);
const refreshTokenTtl = `${refreshTokenTtlDays}d`;
```

---

### 9. Budget Plan Update Is Not Atomic Against Concurrent Edits

**File:** `src/repositories/budget-plan.ts`

The delete-then-insert approach has a TOCTOU window: two simultaneous updates can silently overwrite each other.

**Fix:** Add an `updated_at` column and check it before committing:

```sql
UPDATE budget_plans SET updated_at = NOW() WHERE id = $1 AND updated_at = $2
```

If `rowCount === 0`, the plan was modified since the client last read it — return `409 Conflict`.

---

### 10. Plaid Token Decryption Not Wrapped in try/catch

**File:** `src/repositories/plaid.ts` (~line 109)

A corrupted token record throws an unhandled exception that propagates as a 500.

**Fix:**

```ts
let accessToken: string;
try {
  accessToken = decryptPlaidAccessToken(row.encrypted_access_token);
} catch {
  throw new AppError(500, 'Failed to decrypt bank credentials');
}
```

---

## Low Priority

### 11. No Request ID / Correlation ID

**File:** `src/index.ts`

Without a request ID, tracing a specific failure in logs requires correlating timestamps, which is error-prone.

**Fix:** Add early middleware:

```ts
import { randomUUID } from 'crypto';
app.use((req, _res, next) => {
  req.id = req.headers['x-request-id'] as string ?? randomUUID();
  next();
});
```

Include `req.id` in all log lines and error responses.

---

### 12. No Audit Logging for Failed Auth Attempts

**File:** `src/middleware/auth.ts`, `src/services/auth.ts`

Failed OTP verifications are silent. Without logging, brute-force attacks are invisible.

**Fix:** Log on every failed verification:

```ts
console.warn(`[AUTH FAIL] email=${email} ip=${req.ip} reason=invalid_code`);
```

---

### 13. Logout Does Not Revoke on Token Mismatch

**File:** `src/services/auth.ts`

If the refresh token provided at logout is already invalid or mismatched, the function returns success without revoking anything. A leaked token stays live.

**Fix:** Always attempt revocation; treat lookup failure as a non-error (the token is already gone) but never silently succeed when the intent was to revoke.

---

### 14. Hardcoded Magic Numbers

Several values are scattered inline with no explanation:

| Value | Location | Should be |
|-------|----------|-----------|
| `100` | Plaid sync page size | `PLAID_SYNC_PAGE_SIZE` |
| `200` | Transaction query limit | `TRANSACTION_QUERY_LIMIT` |
| `30` | OTP expiry (minutes) | `OTP_EXPIRY_MINUTES` |
| `5` | Max auth attempts | `MAX_AUTH_ATTEMPTS` |

**Fix:** Consolidate into `src/config/constants.ts`.

---

### 15. No Database Query Timeout

**File:** `src/db/pool.ts`

Long-running queries hold pool connections indefinitely, starving other requests under load.

**Fix:**

```ts
const pool = new Pool({
  connectionString: env.databaseUrl,
  statement_timeout: 10_000,   // 10 s
  query_timeout:     10_000,
});
```

---

## What's Already Solid

- Parameterized queries used consistently (except the `sortCol` case above)
- Proper `BEGIN / COMMIT / ROLLBACK` transaction handling in repositories
- Refresh token rotation on every use
- Plaid access tokens AES-encrypted at rest
- Clean route → service → repository layering with no cross-layer leakage
- Global `AppError` + central error handler keeps HTTP responses consistent
