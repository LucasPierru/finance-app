-- Rules saved by "Also change similar transactions": transactions synced later from a merchant
-- similar to `merchant` get the same category, sub-category, flow and transfer flag. A rule only
-- touches transactions when they first arrive, so later edits by the user are never overwritten.
CREATE TABLE IF NOT EXISTS category_rules (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  -- The merchant (or name) of the transaction the rule was made from, as shown to the user.
  merchant TEXT NOT NULL,
  category_id TEXT REFERENCES categories(id) ON DELETE CASCADE,
  sub_category_id TEXT REFERENCES subcategories(id) ON DELETE SET NULL,
  -- NULL keeps what the bank says.
  flow TEXT CHECK (flow IN ('income', 'expense')),
  is_internal BOOLEAN,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS category_rules_user_merchant_idx
  ON category_rules (user_id, LOWER(merchant));
