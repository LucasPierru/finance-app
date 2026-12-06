-- Migration 008: Fix plaid_items primary key
-- Changes PK from user_id to item_id so users can connect multiple banks.
-- user_id becomes a regular NOT NULL column with a FK and index.

ALTER TABLE plaid_items DROP CONSTRAINT plaid_items_pkey;
ALTER TABLE plaid_items ADD PRIMARY KEY (item_id);
ALTER TABLE plaid_items ALTER COLUMN user_id SET NOT NULL;

CREATE INDEX IF NOT EXISTS plaid_items_user_idx ON plaid_items(user_id);
