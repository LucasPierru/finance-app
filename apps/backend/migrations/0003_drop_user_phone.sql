-- The phone number was optional and no feature used it (SRS open question 5, FIN-NFR-24).
ALTER TABLE users DROP COLUMN IF EXISTS phone;
