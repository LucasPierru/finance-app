-- Net worth (FIN-FR-50 to FIN-FR-52).

-- One balance per bank account per day, written at each sync. A day without a sync carries the
-- last known balance forward. Disconnecting a bank deletes its accounts and, with them, this
-- history (the data came from that bank).
CREATE TABLE account_balances (
  account_id TEXT NOT NULL REFERENCES plaid_accounts(account_id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  day DATE NOT NULL,
  balance NUMERIC(14, 2) NOT NULL,
  PRIMARY KEY (account_id, day)
);
CREATE INDEX account_balances_user_day_idx ON account_balances(user_id, day);

-- Today's balances start the history for banks connected before this migration.
INSERT INTO account_balances (account_id, user_id, day, balance)
SELECT account_id, user_id, CURRENT_DATE, current_balance
FROM plaid_accounts
WHERE current_balance IS NOT NULL;

-- Things the bank connection doesn't cover: a car, an account at an unsupported institution, a
-- student loan. The value counts from its date onward.
CREATE TABLE manual_assets (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  is_debt BOOLEAN NOT NULL DEFAULT false,
  value NUMERIC(14, 2) NOT NULL CHECK (value >= 0),
  value_date DATE NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX manual_assets_user_idx ON manual_assets(user_id);
