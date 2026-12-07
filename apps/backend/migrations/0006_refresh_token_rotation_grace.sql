-- When a refresh token was retired by a rotation (as opposed to a logout). For a few seconds after
-- that, the old token is still accepted, so two requests that refresh at the same time (a reloaded
-- tab, a preload) both get a session instead of one of them signing the user out.
ALTER TABLE refresh_tokens ADD COLUMN IF NOT EXISTS rotated_at TIMESTAMPTZ;
