-- Gold in the bank. Only who has some has a row.
CREATE TABLE character_banks (
    character_id INT UNSIGNED NOT NULL,
    balance BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id),
    CONSTRAINT character_banks_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
