-- Whether the character helped to defeat an echo warden of the race.
ALTER TABLE character_hunts
    ADD COLUMN warden TINYINT UNSIGNED NOT NULL DEFAULT 0;
