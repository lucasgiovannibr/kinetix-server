-- Charm points earned, spent or not, and echoes not given by charms. What was
-- spent is what the charms cost.
ALTER TABLE characters
    ADD COLUMN charm_points INT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN charm_echoes INT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN charm_expansion TINYINT UNSIGNED NOT NULL DEFAULT 0;

-- Monsters killed, by race, for the bestiary and the bosstiary.
CREATE TABLE character_hunts (
    character_id INT UNSIGNED NOT NULL,
    race SMALLINT UNSIGNED NOT NULL,
    kills INT UNSIGNED NOT NULL,
    -- Shown in the tracker of the client.
    tracked TINYINT UNSIGNED NOT NULL DEFAULT 0,
    PRIMARY KEY (character_id, race),
    CONSTRAINT character_hunts_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE character_charms (
    character_id INT UNSIGNED NOT NULL,
    -- As the client numbers them.
    charm TINYINT UNSIGNED NOT NULL,
    -- From 1 to 3; 0 for one given back.
    tier TINYINT UNSIGNED NOT NULL,
    -- The race it works against; 0 for none.
    race SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    PRIMARY KEY (character_id, charm),
    CONSTRAINT character_charms_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
