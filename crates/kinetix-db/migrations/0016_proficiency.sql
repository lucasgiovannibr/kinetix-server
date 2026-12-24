-- What characters learned about each weapon, by item type.
CREATE TABLE character_weapons (
    character_id INT UNSIGNED NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    experience INT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, type_id),
    CONSTRAINT character_weapons_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- The perk picked in each level of a weapon, both counted from zero.
CREATE TABLE character_weapon_perks (
    character_id INT UNSIGNED NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    level TINYINT UNSIGNED NOT NULL,
    place TINYINT UNSIGNED NOT NULL,
    -- What it was turned into, as the client numbers it, or zero, and its rank.
    shape SMALLINT UNSIGNED NOT NULL,
    shape_rank TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, type_id, level),
    CONSTRAINT character_weapon_perks_weapon FOREIGN KEY (character_id, type_id)
        REFERENCES character_weapons (character_id, type_id) ON DELETE CASCADE
) ENGINE = InnoDB;
