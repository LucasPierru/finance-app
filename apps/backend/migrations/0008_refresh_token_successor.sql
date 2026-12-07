-- The token a refresh token was exchanged for. While that successor has never been used, the old
-- token can still be exchanged: if the response carrying the new cookies is lost (a reload, a
-- dropped connection), the browser still holds the old token and its next refresh recovers the
-- session instead of signing the user out. Once the successor is used, the old token is dead.
ALTER TABLE refresh_tokens
  ADD COLUMN IF NOT EXISTS replaced_by UUID REFERENCES refresh_tokens(id) ON DELETE SET NULL;
