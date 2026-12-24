-- Each world has a database of its own. This single row tells whose it is, so
-- that a server never opens the database of another world.
CREATE TABLE world (
    single TINYINT UNSIGNED NOT NULL PRIMARY KEY DEFAULT 1,
    id INT UNSIGNED NOT NULL,
    CONSTRAINT world_single CHECK (single = 1)
) ENGINE = InnoDB;

-- One row per start of the server. Only the latest one may write, so a server
-- left running by mistake cannot overwrite what the new one saves.
CREATE TABLE server_runs (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    started_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP())
) ENGINE = InnoDB;

-- Only what cannot be worked out: the level comes from the experience; the
-- maximum health, mana and capacity, from the level and the vocation. What
-- belongs to one system (bank, blessings, prey...) goes in a table of its own.
CREATE TABLE characters (
    -- Given by the website and unique in all worlds.
    id INT UNSIGNED NOT NULL PRIMARY KEY,
    -- Accounts belong to the website and may have characters in many worlds.
    account_id INT UNSIGNED NOT NULL,
    name VARCHAR(29) NOT NULL,
    -- 0 female, 1 male.
    sex TINYINT UNSIGNED NOT NULL,
    vocation TINYINT UNSIGNED NOT NULL,
    -- Where the character returns to after death.
    town_id INT UNSIGNED NOT NULL,
    experience BIGINT UNSIGNED NOT NULL,
    health INT UNSIGNED NOT NULL,
    mana INT UNSIGNED NOT NULL,
    soul TINYINT UNSIGNED NOT NULL,
    stamina_minutes SMALLINT UNSIGNED NOT NULL,
    offline_training_seconds SMALLINT UNSIGNED NOT NULL,
    x SMALLINT UNSIGNED NOT NULL,
    y SMALLINT UNSIGNED NOT NULL,
    z TINYINT UNSIGNED NOT NULL,
    look SMALLINT UNSIGNED NOT NULL,
    look_head TINYINT UNSIGNED NOT NULL,
    look_body TINYINT UNSIGNED NOT NULL,
    look_legs TINYINT UNSIGNED NOT NULL,
    look_feet TINYINT UNSIGNED NOT NULL,
    look_addons TINYINT UNSIGNED NOT NULL,
    created_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP()),
    -- Time away gives back stamina and trains skills.
    last_login_at DATETIME NULL,
    last_logout_at DATETIME NULL,
    UNIQUE KEY characters_name (name),
    KEY characters_account (account_id),
    CONSTRAINT characters_sex CHECK (sex <= 1)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

CREATE TABLE character_skills (
    character_id INT UNSIGNED NOT NULL,
    -- 0 magic, 1 fist, 2 club, 3 sword, 4 axe, 5 distance, 6 shielding, 7 fishing.
    skill TINYINT UNSIGNED NOT NULL,
    level SMALLINT UNSIGNED NOT NULL,
    tries BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, skill),
    CONSTRAINT character_skills_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE items (
    -- Given once and never reused: the same item cannot be in two places.
    id BIGINT UNSIGNED NOT NULL PRIMARY KEY,
    character_id INT UNSIGNED NOT NULL,
    -- The item it is inside of; NULL when worn.
    container_id BIGINT UNSIGNED NULL,
    -- Body slot when worn; otherwise only the order inside the container.
    position INT NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    -- Amount, fluid or charges, depending on the type.
    count SMALLINT UNSIGNED NOT NULL,
    attributes JSON NULL,
    KEY items_character (character_id),
    CONSTRAINT items_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;
