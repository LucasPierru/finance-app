-- When the user finished or dismissed the first-run setup (FIN-FR-65). Until then the frontend
-- offers it. Users who existed before onboarding are counted as done.
ALTER TABLE users ADD COLUMN onboarding_finished_at TIMESTAMPTZ;
UPDATE users SET onboarding_finished_at = NOW();
