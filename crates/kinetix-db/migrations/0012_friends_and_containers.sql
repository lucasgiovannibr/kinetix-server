-- The list of friends of an account, the same for all its characters.
CREATE TABLE account_friends (
    account_id INT UNSIGNED NOT NULL,
    -- May belong to a character who was never in this database.
    character_id INT UNSIGNED NOT NULL,
    -- As it was when the friend was added.
    name VARCHAR(64) NOT NULL,
    description VARCHAR(128) NOT NULL DEFAULT '',
    icon TINYINT UNSIGNED NOT NULL DEFAULT 0,
    notify TINYINT UNSIGNED NOT NULL DEFAULT 0,
    -- One bit for each group, the first one for group 1.
    in_groups TINYINT UNSIGNED NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, character_id)
) ENGINE = InnoDB;

-- Groups an account made, from number 4. The first three are always the same.
CREATE TABLE account_friend_groups (
    account_id INT UNSIGNED NOT NULL,
    number TINYINT UNSIGNED NOT NULL,
    name VARCHAR(64) NOT NULL,
    PRIMARY KEY (account_id, number)
) ENGINE = InnoDB;

-- Whether loot without a place of its own goes to the backpack.
ALTER TABLE characters
    ADD COLUMN loot_to_backpack TINYINT UNSIGNED NOT NULL DEFAULT 0;

-- Containers chosen for each category of things.
CREATE TABLE character_containers (
    character_id INT UNSIGNED NOT NULL,
    category TINYINT UNSIGNED NOT NULL,
    -- 0 for loot, 1 for what comes from anywhere else.
    purpose TINYINT UNSIGNED NOT NULL,
    item_id BIGINT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, category, purpose),
    CONSTRAINT character_containers_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;
