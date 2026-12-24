-- Cards for preys, whether the third prey was bought, the bosses chosen to get
-- more from and how often one was taken out.
ALTER TABLE characters
    ADD COLUMN prey_cards INT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN all_preys TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN boss_one SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN boss_two SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN boss_removals TINYINT UNSIGNED NOT NULL DEFAULT 0;

CREATE TABLE character_preys (
    character_id INT UNSIGNED NOT NULL,
    slot TINYINT UNSIGNED NOT NULL,
    -- The monster hunted; 0 for none.
    race SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    -- 0 damage, 1 defense, 2 experience, 3 loot. Without stars there is none.
    bonus TINYINT UNSIGNED NOT NULL DEFAULT 0,
    stars TINYINT UNSIGNED NOT NULL DEFAULT 0,
    seconds SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    -- 0 nothing, 1 another bonus, 2 the same one, when the time is over.
    renewal TINYINT UNSIGNED NOT NULL DEFAULT 0,
    -- Paid to choose any monster.
    any_race TINYINT UNSIGNED NOT NULL DEFAULT 0,
    -- Unix time from which another list costs nothing.
    free_at BIGINT UNSIGNED NOT NULL DEFAULT 0,
    -- Races to choose from, two bytes each.
    choices VARBINARY(64) NOT NULL,
    PRIMARY KEY (character_id, slot),
    CONSTRAINT character_preys_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
