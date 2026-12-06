-- Migration 010
-- Safe to run once on a database created from an older schema.sql. Runs in a single transaction.
-- Budget plan lines can be a buffer fund (small unplanned costs) or a savings goal (a purchase
-- by a target month), next to the usual spending lines.
BEGIN;

ALTER TABLE budget_plan_items
  ADD COLUMN IF NOT EXISTS kind TEXT NOT NULL DEFAULT 'spending'
    CHECK (kind IN ('spending', 'buffer', 'goal')),
  ADD COLUMN IF NOT EXISTS name TEXT,
  ADD COLUMN IF NOT EXISTS target_amount NUMERIC(14, 2) CHECK (target_amount > 0),
  ADD COLUMN IF NOT EXISTS saved_amount NUMERIC(14, 2) NOT NULL DEFAULT 0
    CHECK (saved_amount >= 0),
  ADD COLUMN IF NOT EXISTS target_date DATE;

-- A goal's stored amount is only a snapshot and may be 0 once the goal is funded.
ALTER TABLE budget_plan_items DROP CONSTRAINT IF EXISTS budget_plan_items_amount_check;
ALTER TABLE budget_plan_items
  ADD CONSTRAINT budget_plan_items_amount_check CHECK (amount > 0 OR (kind = 'goal' AND amount >= 0)),
  ADD CONSTRAINT budget_plan_items_fund_check CHECK (
    kind = 'spending' OR (name IS NOT NULL AND target_amount IS NOT NULL)),
  ADD CONSTRAINT budget_plan_items_goal_check CHECK (kind <> 'goal' OR target_date IS NOT NULL);

COMMIT;
