-- Baseline: the schema as of sql/migration-010 (2026-12-06). Databases created before
-- migrations were tracked are adopted at this version without running it (see src/db.rs).

CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TABLE IF NOT EXISTS users (
  id TEXT PRIMARY KEY,
  email TEXT,
  name TEXT,
  phone TEXT,
  birth_date DATE,
  email_verified_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS users_email_idx ON users(email) WHERE email IS NOT NULL;

-- user_id NULL: a default category everyone sees (seed-categories.sql).
-- user_id set: a category that user created, visible only to them.
CREATE TABLE IF NOT EXISTS categories (
  id TEXT PRIMARY KEY,
  user_id TEXT REFERENCES users(id) ON DELETE CASCADE,
  type TEXT NOT NULL CHECK (type IN ('income', 'expense')),
  name TEXT NOT NULL,
  keywords TEXT[] NOT NULL DEFAULT '{}'::text[],
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS categories_default_name_idx ON categories(type, name) WHERE user_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS categories_user_name_idx ON categories(user_id, type, LOWER(name)) WHERE user_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS subcategories (
  id TEXT PRIMARY KEY,
  category_id TEXT NOT NULL REFERENCES categories(id) ON DELETE CASCADE,
  type TEXT NOT NULL CHECK (type IN ('income', 'expense')),
  name TEXT NOT NULL,
  keywords TEXT[] NOT NULL DEFAULT '{}'::text[],
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (category_id, name)
);

CREATE INDEX IF NOT EXISTS subcategories_category_idx ON subcategories(category_id);

CREATE TABLE IF NOT EXISTS transactions (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  source TEXT NOT NULL CHECK (source IN ('manual', 'plaid')),
  flow TEXT NOT NULL CHECK (flow IN ('income', 'expense')),
  name TEXT NOT NULL,
  amount NUMERIC(14, 2) NOT NULL CHECK (amount >= 0),
  date DATE NOT NULL,
  category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
  -- manual-specific (null for plaid)
  raw_amount TEXT,
  frequency TEXT CHECK (frequency IN ('weekly', 'biweekly', 'monthly', 'yearly')),
  -- plaid-specific (null for manual)
  account_id TEXT,
  merchant_name TEXT,
  iso_currency_code TEXT,
  plaid_category JSONB NOT NULL DEFAULT '[]'::jsonb,
  pending BOOLEAN NOT NULL DEFAULT FALSE,
  personal_finance_category TEXT,
  personal_finance_category_detailed TEXT,
  is_internal BOOLEAN NOT NULL DEFAULT FALSE,
  sub_category_id TEXT REFERENCES subcategories(id) ON DELETE SET NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS transactions_user_source_idx ON transactions(user_id, source);
CREATE INDEX IF NOT EXISTS transactions_user_date_idx ON transactions(user_id, date DESC);
CREATE INDEX IF NOT EXISTS transactions_category_idx ON transactions(category_id);
CREATE INDEX IF NOT EXISTS transactions_sub_category_idx ON transactions(sub_category_id);
CREATE INDEX IF NOT EXISTS transactions_merchant_trgm_idx ON transactions USING GIN (LOWER(COALESCE(merchant_name, name)) gin_trgm_ops);


CREATE TABLE IF NOT EXISTS investment_settings (
  user_id TEXT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
  annual_return NUMERIC(8, 2) NOT NULL,
  years INTEGER NOT NULL,
  initial_amount NUMERIC(14, 2) NOT NULL,
  dividend_yield NUMERIC(8, 2) NOT NULL,
  income_growth NUMERIC(8, 2) NOT NULL,
  expense_growth NUMERIC(8, 2) NOT NULL,
  -- Projection page: financial-independence target (0 = none), scenarios and inflation.
  fi_target NUMERIC(14, 2) NOT NULL DEFAULT 0,
  pessimistic_return NUMERIC(8, 2) NOT NULL DEFAULT 4,
  optimistic_return NUMERIC(8, 2) NOT NULL DEFAULT 10,
  show_pessimistic BOOLEAN NOT NULL DEFAULT TRUE,
  show_optimistic BOOLEAN NOT NULL DEFAULT TRUE,
  inflation_rate NUMERIC(8, 2) NOT NULL DEFAULT 3,
  show_real_values BOOLEAN NOT NULL DEFAULT FALSE,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS login_codes (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  email TEXT NOT NULL,
  code_hash TEXT NOT NULL,
  expires_at TIMESTAMPTZ NOT NULL,
  consumed_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS login_codes_email_created_idx ON login_codes(email, created_at DESC);

CREATE TABLE IF NOT EXISTS refresh_tokens (
  id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  token_hash TEXT NOT NULL UNIQUE,
  expires_at TIMESTAMPTZ NOT NULL,
  revoked_at TIMESTAMPTZ,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS refresh_tokens_user_idx ON refresh_tokens(user_id);

CREATE TABLE IF NOT EXISTS plaid_items (
  item_id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  access_token TEXT NOT NULL,
  institution_name TEXT,
  cursor TEXT,
  last_sync_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS plaid_items_user_idx ON plaid_items(user_id);

CREATE TABLE IF NOT EXISTS plaid_accounts (
  account_id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  item_id TEXT NOT NULL REFERENCES plaid_items(item_id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  official_name TEXT,
  mask TEXT,
  type TEXT NOT NULL,
  subtype TEXT,
  current_balance NUMERIC(14, 2),
  available_balance NUMERIC(14, 2),
  iso_currency_code TEXT
);

CREATE INDEX IF NOT EXISTS plaid_accounts_user_idx ON plaid_accounts(user_id);
CREATE INDEX IF NOT EXISTS plaid_accounts_item_idx ON plaid_accounts(item_id);

CREATE TABLE IF NOT EXISTS budget_plans (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  is_favorite BOOLEAN NOT NULL DEFAULT false,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS budget_plans_user_idx ON budget_plans(user_id);

CREATE TABLE IF NOT EXISTS budget_plan_items (
  id TEXT PRIMARY KEY,
  plan_id TEXT NOT NULL REFERENCES budget_plans(id) ON DELETE CASCADE,
  category_id TEXT REFERENCES categories(id) ON DELETE SET NULL,
  category_name TEXT,
  sub_category_id TEXT REFERENCES subcategories(id) ON DELETE SET NULL,
  sub_category_name TEXT,
  amount NUMERIC(14, 2) NOT NULL,
  period TEXT NOT NULL CHECK (period IN ('weekly', 'biweekly', 'monthly', 'yearly')),
  flow TEXT NOT NULL DEFAULT 'expense' CHECK (flow IN ('income', 'expense')),
  -- spending: a limit tracked against transactions; buffer: a fund for small unplanned costs;
  -- goal: saving for a purchase by target_date. Buffers and goals are always monthly expenses.
  kind TEXT NOT NULL DEFAULT 'spending' CHECK (kind IN ('spending', 'buffer', 'goal')),
  name TEXT,
  target_amount NUMERIC(14, 2) CHECK (target_amount > 0),
  saved_amount NUMERIC(14, 2) NOT NULL DEFAULT 0 CHECK (saved_amount >= 0),
  target_date DATE,
  CONSTRAINT budget_plan_items_amount_check CHECK (amount > 0 OR (kind = 'goal' AND amount >= 0)),
  CONSTRAINT budget_plan_items_fund_check CHECK (
    kind = 'spending' OR (name IS NOT NULL AND target_amount IS NOT NULL)),
  CONSTRAINT budget_plan_items_goal_check CHECK (kind <> 'goal' OR target_date IS NOT NULL),
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS budget_plan_items_plan_idx ON budget_plan_items(plan_id);
