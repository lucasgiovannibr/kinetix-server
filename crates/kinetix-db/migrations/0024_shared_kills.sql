-- In open worlds, several players answer for the same death, each for a part
-- of it, in hundredths.
ALTER TABLE character_kills ADD COLUMN part TINYINT UNSIGNED NOT NULL DEFAULT 100;
