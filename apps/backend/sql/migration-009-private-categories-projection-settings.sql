-- Migration 009
-- 1. Categories a user creates become private to that user. Until now every category was shared,
--    so one user's custom category names were visible to everyone.
-- 2. The projection page's FI target, scenarios and inflation are saved with the other settings.
-- 3. The unused `budgets` table (replaced by budget_plans) is dropped.
-- 4. The trigram index from schema.sql is added if it's missing.
-- Safe to run once on a database created from an older schema.sql. Runs in a single transaction.

BEGIN;

-- ── 1. Private categories ────────────────────────────────────────────────────

ALTER TABLE categories ADD COLUMN IF NOT EXISTS user_id TEXT REFERENCES users(id) ON DELETE CASCADE;
-- Names were unique across everyone; now they're unique among the defaults and per user (below).
ALTER TABLE categories DROP CONSTRAINT IF EXISTS categories_type_name_key;

-- The default categories from seed-categories.sql stay shared (user_id NULL).
CREATE TEMP TABLE default_categories (type TEXT, name TEXT) ON COMMIT DROP;
INSERT INTO default_categories VALUES
  ('income', 'Salary'), ('income', 'Freelance'), ('income', 'Bonus'), ('income', 'Business'),
  ('income', 'Investments'), ('income', 'Dividends'), ('income', 'Interest'), ('income', 'Rental Income'),
  ('income', 'Benefits'), ('expense', 'Housing'), ('expense', 'Utilities'), ('expense', 'Food'),
  ('expense', 'Transport'), ('expense', 'Healthcare'), ('expense', 'Insurance'), ('expense', 'Debt Payments'),
  ('expense', 'Education'), ('expense', 'Shopping'), ('expense', 'Entertainment');

-- Who uses each user-created category, through transactions, recurring entries or budget plans.
CREATE TEMP TABLE custom_category_users ON COMMIT DROP AS
SELECT DISTINCT refs.category_id, refs.user_id
FROM (
  SELECT category_id, user_id FROM transactions WHERE category_id IS NOT NULL
  UNION ALL
  SELECT i.category_id, p.user_id
  FROM budget_plan_items i JOIN budget_plans p ON p.id = i.plan_id
  WHERE i.category_id IS NOT NULL
) refs
JOIN categories c ON c.id = refs.category_id
WHERE c.user_id IS NULL
  AND NOT EXISTS (SELECT 1 FROM default_categories d WHERE d.type = c.type AND d.name = c.name);

-- Used by one user: it becomes theirs.
UPDATE categories c
SET user_id = u.user_id
FROM custom_category_users u
WHERE c.id = u.category_id
  AND (SELECT COUNT(*) FROM custom_category_users o WHERE o.category_id = c.id) = 1;

-- Used by several users: the first keeps it, every other user gets a private copy.
CREATE TEMP TABLE category_copies ON COMMIT DROP AS
SELECT u.category_id AS old_id, u.user_id, gen_random_uuid()::text AS new_id
FROM custom_category_users u
WHERE u.user_id <> (SELECT MIN(o.user_id) FROM custom_category_users o WHERE o.category_id = u.category_id);

INSERT INTO categories (id, user_id, type, name, keywords, created_at)
SELECT cc.new_id, cc.user_id, c.type, c.name, c.keywords, c.created_at
FROM category_copies cc JOIN categories c ON c.id = cc.old_id;

UPDATE transactions t SET category_id = cc.new_id, sub_category_id = NULL
FROM category_copies cc
WHERE t.category_id = cc.old_id AND t.user_id = cc.user_id;

UPDATE budget_plan_items i SET category_id = cc.new_id, sub_category_id = NULL
FROM category_copies cc, budget_plans p
WHERE p.id = i.plan_id AND i.category_id = cc.old_id AND p.user_id = cc.user_id;

UPDATE categories c
SET user_id = (SELECT MIN(o.user_id) FROM custom_category_users o WHERE o.category_id = c.id)
WHERE c.user_id IS NULL
  AND c.id IN (SELECT old_id FROM category_copies);

-- Used by nobody: there is no owner to give it to, and keeping it shared would keep it visible to all.
DELETE FROM categories c
WHERE c.user_id IS NULL
  AND NOT EXISTS (SELECT 1 FROM default_categories d WHERE d.type = c.type AND d.name = c.name);

-- Names are unique among the defaults, and per user among their own categories.
CREATE UNIQUE INDEX IF NOT EXISTS categories_default_name_idx ON categories(type, name) WHERE user_id IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS categories_user_name_idx ON categories(user_id, type, LOWER(name)) WHERE user_id IS NOT NULL;

-- ── 2. Projection settings ───────────────────────────────────────────────────

ALTER TABLE investment_settings
  ADD COLUMN IF NOT EXISTS fi_target NUMERIC(14, 2) NOT NULL DEFAULT 0,
  ADD COLUMN IF NOT EXISTS pessimistic_return NUMERIC(8, 2) NOT NULL DEFAULT 4,
  ADD COLUMN IF NOT EXISTS optimistic_return NUMERIC(8, 2) NOT NULL DEFAULT 10,
  ADD COLUMN IF NOT EXISTS show_pessimistic BOOLEAN NOT NULL DEFAULT TRUE,
  ADD COLUMN IF NOT EXISTS show_optimistic BOOLEAN NOT NULL DEFAULT TRUE,
  ADD COLUMN IF NOT EXISTS inflation_rate NUMERIC(8, 2) NOT NULL DEFAULT 3,
  ADD COLUMN IF NOT EXISTS show_real_values BOOLEAN NOT NULL DEFAULT FALSE;

-- ── 3. Unused table ──────────────────────────────────────────────────────────

DROP TABLE IF EXISTS budgets;

-- ── 4. Catch up with schema.sql ──────────────────────────────────────────────

-- Speeds up "apply to similar transactions". Older databases may not have it.
CREATE EXTENSION IF NOT EXISTS pg_trgm;
CREATE INDEX IF NOT EXISTS transactions_merchant_trgm_idx
  ON transactions USING GIN (LOWER(COALESCE(merchant_name, name)) gin_trgm_ops);

COMMIT;
