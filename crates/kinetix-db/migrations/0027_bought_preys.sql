-- Who has no premium time may buy the second prey too. The first time all charms
-- are given back is free.
ALTER TABLE characters
    CHANGE COLUMN all_preys third_prey TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN second_prey TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN charms_reset TINYINT UNSIGNED NOT NULL DEFAULT 0;
