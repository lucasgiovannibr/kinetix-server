-- What players tell the staff about: mistakes of the game and other players.
CREATE TABLE reports (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    -- 1 map, 2 typo, 3 technical, 4 other mistake; 5 name, 6 statement, 7 bot,
    -- 8 name of a hireling, 9 text on an item.
    kind TINYINT UNSIGNED NOT NULL,
    -- The rule that was broken, as the client numbers it.
    reason TINYINT UNSIGNED NOT NULL,
    -- Both stay here even if the characters do not.
    reporter_id INT UNSIGNED NOT NULL,
    reporter_name VARCHAR(29) NOT NULL,
    accused_id INT UNSIGNED NULL,
    accused_name VARCHAR(64) NOT NULL DEFAULT '',
    -- What was said or written, as the server knows it.
    words TEXT NOT NULL,
    comment TEXT NOT NULL,
    translation TEXT NOT NULL,
    x SMALLINT UNSIGNED NOT NULL,
    y SMALLINT UNSIGNED NOT NULL,
    z TINYINT UNSIGNED NOT NULL,
    created_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP()),
    -- When someone of the staff was done with it.
    handled_at DATETIME NULL,
    KEY reports_waiting (handled_at, created_at),
    KEY reports_reporter (reporter_id, created_at)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

-- Who may find a character with a spell, for those who chose it.
CREATE TABLE character_exiva (
    character_id INT UNSIGNED NOT NULL PRIMARY KEY,
    -- One bit each: everyone, own guild, party, friends, listed characters and
    -- listed guilds.
    allowed TINYINT UNSIGNED NOT NULL,
    CONSTRAINT character_exiva_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE character_exiva_names (
    character_id INT UNSIGNED NOT NULL,
    -- 0 for a character, 1 for a guild.
    kind TINYINT UNSIGNED NOT NULL,
    number INT UNSIGNED NOT NULL,
    -- As it was when it was listed.
    name VARCHAR(64) NOT NULL,
    PRIMARY KEY (character_id, kind, number),
    CONSTRAINT character_exiva_names_character FOREIGN KEY (character_id)
        REFERENCES character_exiva (character_id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;
