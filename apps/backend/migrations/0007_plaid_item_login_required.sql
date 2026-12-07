-- Set when Plaid answers ITEM_LOGIN_REQUIRED for a bank (password changed, new MFA, consent
-- expired...): the user has to sign in to the bank again through Plaid Link's update mode. The
-- next successful sync clears it.
ALTER TABLE plaid_items ADD COLUMN IF NOT EXISTS login_required BOOLEAN NOT NULL DEFAULT FALSE;
