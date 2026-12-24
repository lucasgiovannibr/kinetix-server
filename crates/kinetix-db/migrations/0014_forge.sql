-- Dust for the forge and the most of it a character can have.
ALTER TABLE characters
    ADD COLUMN dust SMALLINT UNSIGNED NOT NULL DEFAULT 0,
    ADD COLUMN dust_limit SMALLINT UNSIGNED NOT NULL DEFAULT 100;

-- The last things a character did at the forge.
CREATE TABLE character_forgings (
    character_id INT UNSIGNED NOT NULL,
    position SMALLINT UNSIGNED NOT NULL,
    forged_at BIGINT UNSIGNED NOT NULL,
    -- 0 fusion, 1 transfer, 2 conversion, 3 and 4 the first two converged.
    work TINYINT UNSIGNED NOT NULL,
    first_type SMALLINT UNSIGNED NOT NULL,
    second_type SMALLINT UNSIGNED NOT NULL,
    tier TINYINT UNSIGNED NOT NULL,
    worked TINYINT UNSIGNED NOT NULL,
    -- What it gave besides, as the client numbers it.
    luck TINYINT UNSIGNED NOT NULL,
    cores TINYINT UNSIGNED NOT NULL,
    dust SMALLINT UNSIGNED NOT NULL,
    gold BIGINT UNSIGNED NOT NULL,
    -- The amount made by a conversion, or the new limit.
    made SMALLINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, position),
    CONSTRAINT character_forgings_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
