-- The mount ridden last, by number, with its colors, and the look of the
-- familiar. Zeros for none.
ALTER TABLE characters
    ADD COLUMN mount SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN mount_head TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN mount_body TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN mount_legs TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN mount_feet TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN any_mount TINYINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN familiar SMALLINT UNSIGNED NOT NULL DEFAULT 0;

CREATE TABLE character_outfits (
    character_id INT UNSIGNED NOT NULL,
    look SMALLINT UNSIGNED NOT NULL,
    -- One bit for each.
    addons TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, look),
    CONSTRAINT character_outfits_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE character_companions (
    character_id INT UNSIGNED NOT NULL,
    -- 1 mounts, by number; 2 familiars, by look.
    kind TINYINT UNSIGNED NOT NULL,
    companion SMALLINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, kind, companion),
    CONSTRAINT character_companions_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
