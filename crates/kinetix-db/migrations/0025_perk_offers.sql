-- What a character paid to be offered for a perk and did not choose yet.
CREATE TABLE character_perk_offers (
    character_id INT UNSIGNED NOT NULL,
    -- The client answers by the order they were shown in.
    position TINYINT UNSIGNED NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    level TINYINT UNSIGNED NOT NULL,
    place TINYINT UNSIGNED NOT NULL,
    shape SMALLINT UNSIGNED NOT NULL,
    shape_rank TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, position),
    CONSTRAINT character_perk_offers_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
