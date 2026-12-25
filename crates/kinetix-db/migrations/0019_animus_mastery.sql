-- Whether the character defeated the soul of the race in the soulpit. There is
-- a row for it even with no kills.
ALTER TABLE character_hunts
    ADD COLUMN mastered TINYINT UNSIGNED NOT NULL DEFAULT 0;
