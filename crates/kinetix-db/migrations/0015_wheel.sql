-- The wheel of destiny: one bit for each scroll read, whether the first gems
-- were given, and seconds of fighting until the gift of life works again.
ALTER TABLE characters
    ADD COLUMN wheel_scrolls TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN wheel_began TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN gift_left INT UNSIGNED NOT NULL DEFAULT 0;

-- Promotion points in each slice, numbered from 1 as the client does.
CREATE TABLE character_wheel (
    character_id INT UNSIGNED NOT NULL,
    slice TINYINT UNSIGNED NOT NULL,
    points SMALLINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, slice),
    CONSTRAINT character_wheel_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE character_gems (
    character_id INT UNSIGNED NOT NULL,
    number SMALLINT UNSIGNED NOT NULL,
    -- 0 lesser, 1 regular, 2 greater. It has one mod more than that.
    quality TINYINT UNSIGNED NOT NULL,
    first_mod TINYINT UNSIGNED NOT NULL,
    second_mod TINYINT UNSIGNED NOT NULL,
    supreme_mod TINYINT UNSIGNED NOT NULL,
    is_locked TINYINT UNSIGNED NOT NULL,
    -- From 1 to 8, or zero when it is in none.
    vessel TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, number),
    CONSTRAINT character_gems_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- Mods that were made better, which counts for every gem that has them.
CREATE TABLE character_mods (
    character_id INT UNSIGNED NOT NULL,
    is_supreme TINYINT UNSIGNED NOT NULL,
    number TINYINT UNSIGNED NOT NULL,
    grade TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, is_supreme, number),
    CONSTRAINT character_mods_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
