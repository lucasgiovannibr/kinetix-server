-- What only monks have: 0 none, 1 harmony, 2 justice, 3 sustain.
ALTER TABLE characters ADD COLUMN virtue TINYINT UNSIGNED NOT NULL DEFAULT 0 AFTER vocation;

CREATE TABLE character_blessings (
    character_id INT UNSIGNED NOT NULL,
    -- From 1, twist of fate, to 8.
    blessing TINYINT UNSIGNED NOT NULL,
    amount TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, blessing),
    CONSTRAINT character_blessings_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- Only for characters with a skull that lasts.
CREATE TABLE character_skulls (
    character_id INT UNSIGNED NOT NULL PRIMARY KEY,
    -- 4 red, 5 black.
    skull TINYINT UNSIGNED NOT NULL,
    -- Unix time.
    ends_at BIGINT UNSIGNED NOT NULL,
    CONSTRAINT character_skulls_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- Unjustified kills that still count for a skull.
CREATE TABLE character_kills (
    character_id INT UNSIGNED NOT NULL,
    -- Only tells apart kills of the same second.
    position SMALLINT UNSIGNED NOT NULL,
    -- Unix time.
    killed_at BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, position),
    CONSTRAINT character_kills_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- What stays on a character for a while. The game reads it whole and nobody
-- searches in it, so it is kept as the game writes it.
CREATE TABLE character_conditions (
    character_id INT UNSIGNED NOT NULL PRIMARY KEY,
    conditions JSON NOT NULL,
    CONSTRAINT character_conditions_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

CREATE TABLE character_spell_waits (
    character_id INT UNSIGNED NOT NULL,
    spell SMALLINT UNSIGNED NOT NULL,
    -- Unix time.
    ready_at BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, spell),
    CONSTRAINT character_spell_waits_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
