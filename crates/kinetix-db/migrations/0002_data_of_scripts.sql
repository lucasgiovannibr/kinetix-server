-- What scripts keep under names of their own: quests, achievements, delays.
-- Names tell upper from lower case, unlike the rest of the database.
CREATE TABLE character_data (
    character_id INT UNSIGNED NOT NULL,
    name VARCHAR(190) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin NOT NULL,
    value JSON NOT NULL,
    PRIMARY KEY (character_id, name),
    CONSTRAINT character_data_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

-- The same, about the world itself.
CREATE TABLE world_data (
    name VARCHAR(190) CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_bin NOT NULL PRIMARY KEY,
    value JSON NOT NULL
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

-- When the data of the world was brought over from the old database.
ALTER TABLE world ADD COLUMN data_imported_at DATETIME NULL;
