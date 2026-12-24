-- The last deaths of a character.
CREATE TABLE character_falls (
    character_id INT UNSIGNED NOT NULL,
    position SMALLINT UNSIGNED NOT NULL,
    fell_at BIGINT UNSIGNED NOT NULL,
    level INT UNSIGNED NOT NULL,
    -- Who did it, as it is told: "a rat and by Ana".
    fell_by VARCHAR(255) NOT NULL,
    PRIMARY KEY (character_id, position),
    CONSTRAINT character_falls_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- The last players a character killed.
CREATE TABLE character_victims (
    character_id INT UNSIGNED NOT NULL,
    position SMALLINT UNSIGNED NOT NULL,
    killed_at BIGINT UNSIGNED NOT NULL,
    -- Its name then: the victim may be gone.
    name VARCHAR(64) NOT NULL,
    fair TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, position),
    CONSTRAINT character_victims_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- What a ranking needs and only the game can work out. Whatever is in another
-- table, such as experience, is not here.
CREATE TABLE character_scores (
    character_id INT UNSIGNED NOT NULL,
    -- As the client numbers rankings: 14 for boss points.
    ranking TINYINT UNSIGNED NOT NULL,
    points BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, ranking),
    KEY character_scores_ranking (ranking, points),
    CONSTRAINT character_scores_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- Staff plays but does not compete.
ALTER TABLE characters
    ADD COLUMN is_staff TINYINT UNSIGNED NOT NULL DEFAULT 0;

-- Rankings of skills read the best ones only.
CREATE INDEX characters_experience ON characters (experience);
CREATE INDEX character_skills_ranking ON character_skills (skill, level, tries);
