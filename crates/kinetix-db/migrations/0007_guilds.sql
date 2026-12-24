-- Guilds are founded and run on the website, which writes these tables. The
-- game changes only the gold of the bank, the message and the wars.
CREATE TABLE guilds (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    name VARCHAR(60) NOT NULL,
    -- The message members read when they enter the channel of the guild.
    motto VARCHAR(255) NOT NULL DEFAULT '',
    -- Gold.
    bank BIGINT UNSIGNED NOT NULL DEFAULT 0,
    founded_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP()),
    UNIQUE KEY guilds_name (name)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

CREATE TABLE guild_ranks (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    guild_id INT UNSIGNED NOT NULL,
    name VARCHAR(60) NOT NULL,
    -- 1 member, 2 vice leader, 3 leader.
    level TINYINT UNSIGNED NOT NULL,
    KEY guild_ranks_guild (guild_id),
    CONSTRAINT guild_ranks_level CHECK (level BETWEEN 1 AND 3),
    CONSTRAINT guild_ranks_guild FOREIGN KEY (guild_id)
        REFERENCES guilds (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

-- Numbers of characters come from the website: one may be in a guild before
-- it ever enters this world.
CREATE TABLE guild_members (
    character_id INT UNSIGNED NOT NULL PRIMARY KEY,
    guild_id INT UNSIGNED NOT NULL,
    rank_id INT UNSIGNED NOT NULL,
    nick VARCHAR(30) NOT NULL DEFAULT '',
    joined_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP()),
    KEY guild_members_guild (guild_id),
    CONSTRAINT guild_members_guild FOREIGN KEY (guild_id)
        REFERENCES guilds (id) ON DELETE CASCADE,
    CONSTRAINT guild_members_rank FOREIGN KEY (rank_id)
        REFERENCES guild_ranks (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

CREATE TABLE guild_invitations (
    character_id INT UNSIGNED NOT NULL,
    guild_id INT UNSIGNED NOT NULL,
    invited_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP()),
    PRIMARY KEY (character_id, guild_id),
    CONSTRAINT guild_invitations_guild FOREIGN KEY (guild_id)
        REFERENCES guilds (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE guild_wars (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    guild_id INT UNSIGNED NOT NULL,
    enemy_id INT UNSIGNED NOT NULL,
    -- NULL until the other guild accepts it.
    started_at DATETIME NULL,
    -- When it ends by itself, or when it ended.
    ends_at DATETIME NULL,
    kill_limit INT UNSIGNED NOT NULL DEFAULT 0,
    KEY guild_wars_enemy (enemy_id),
    CONSTRAINT guild_wars_guild FOREIGN KEY (guild_id)
        REFERENCES guilds (id) ON DELETE CASCADE,
    CONSTRAINT guild_wars_other FOREIGN KEY (enemy_id)
        REFERENCES guilds (id) ON DELETE CASCADE
) ENGINE = InnoDB;

CREATE TABLE guild_war_kills (
    id INT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    war_id INT UNSIGNED NOT NULL,
    -- The guild of the killer.
    guild_id INT UNSIGNED NOT NULL,
    killer VARCHAR(50) NOT NULL,
    victim VARCHAR(50) NOT NULL,
    killed_at DATETIME NOT NULL,
    KEY guild_war_kills_war (war_id),
    CONSTRAINT guild_war_kills_war FOREIGN KEY (war_id)
        REFERENCES guild_wars (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

ALTER TABLE world ADD COLUMN guilds_imported_at DATETIME NULL;
