-- Buffer funds and savings goals leave budget plans: each user has one list of them, shared by
-- every plan, with a monthly check-in ("did you put that money aside?").
--
-- The fund lines in budget_plan_items are copied here and left in place, so the previous release
-- still works after a rollback. The API no longer returns them, and saving a plan drops them.

CREATE TABLE IF NOT EXISTS goals (
  id TEXT PRIMARY KEY DEFAULT gen_random_uuid()::text,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  -- buffer: a fund for small unplanned costs, topped up by a fixed amount until full;
  -- goal: saving for a purchase by target_date, the monthly amount is computed.
  kind TEXT NOT NULL CHECK (kind IN ('buffer', 'goal')),
  name TEXT NOT NULL,
  target_amount NUMERIC(14, 2) NOT NULL CHECK (target_amount > 0),
  saved_amount NUMERIC(14, 2) NOT NULL DEFAULT 0 CHECK (saved_amount >= 0),
  -- Buffers only: the monthly contribution.
  monthly_amount NUMERIC(14, 2) CHECK (monthly_amount > 0),
  -- Goals only: the first day of the month to have the money by.
  target_date DATE,
  -- Whether the monthly amount is taken out of the budget's income.
  counts_in_budget BOOLEAN NOT NULL DEFAULT TRUE,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  CONSTRAINT goals_buffer_check CHECK (kind <> 'buffer' OR monthly_amount IS NOT NULL),
  CONSTRAINT goals_goal_check CHECK (kind <> 'goal' OR target_date IS NOT NULL)
);

CREATE INDEX IF NOT EXISTS goals_user_idx ON goals (user_id);

-- The answer to a month's check-in: what was put aside that month (0: nothing this month).
-- One per goal and month; answering again replaces it.
CREATE TABLE IF NOT EXISTS goal_check_ins (
  goal_id TEXT NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
  month DATE NOT NULL,
  amount NUMERIC(14, 2) NOT NULL CHECK (amount >= 0),
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  PRIMARY KEY (goal_id, month)
);

-- One copy per user and fund name, preferring the favorite plan, then the latest edit.
INSERT INTO goals (user_id, kind, name, target_amount, saved_amount, monthly_amount, target_date, created_at)
SELECT DISTINCT ON (p.user_id, i.kind, LOWER(TRIM(i.name)))
       p.user_id, i.kind, TRIM(i.name), i.target_amount, i.saved_amount,
       CASE WHEN i.kind = 'buffer' THEN i.amount END, i.target_date, i.created_at
FROM budget_plan_items i
JOIN budget_plans p ON p.id = i.plan_id
WHERE i.kind IN ('buffer', 'goal')
  AND i.name IS NOT NULL AND i.target_amount IS NOT NULL
  AND (i.kind = 'goal' OR i.amount > 0)
  AND (i.kind = 'buffer' OR i.target_date IS NOT NULL)
  AND NOT EXISTS (SELECT 1 FROM goals g WHERE g.user_id = p.user_id)
ORDER BY p.user_id, i.kind, LOWER(TRIM(i.name)), p.is_favorite DESC, i.updated_at DESC;
