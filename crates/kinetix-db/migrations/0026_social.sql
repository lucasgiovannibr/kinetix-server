-- Friendships between accounts, as the Social window of the client shows them.
-- The list of buddies, which is about characters, is another thing.

-- One row for each side: each account puts the other in a group of its own
-- choice. 1 contact, 2 friend, 3 close friend.
CREATE TABLE friendships (
    account_id INT UNSIGNED NOT NULL,
    friend_id INT UNSIGNED NOT NULL,
    in_group TINYINT UNSIGNED NOT NULL,
    -- Unix time.
    since INT UNSIGNED NOT NULL,
    PRIMARY KEY (account_id, friend_id)
) ENGINE = InnoDB;

-- Those not answered yet.
CREATE TABLE friendship_invitations (
    from_account_id INT UNSIGNED NOT NULL,
    to_account_id INT UNSIGNED NOT NULL,
    -- The character that sent it, with the name it had.
    character_name VARCHAR(255) NOT NULL,
    at INT UNSIGNED NOT NULL,
    PRIMARY KEY (from_account_id, to_account_id),
    KEY friendship_invitations_to (to_account_id)
) ENGINE = InnoDB;

-- Accounts whose invitations are not wanted.
CREATE TABLE blocked_accounts (
    account_id INT UNSIGNED NOT NULL,
    blocked_id INT UNSIGNED NOT NULL,
    at INT UNSIGNED NOT NULL,
    PRIMARY KEY (account_id, blocked_id)
) ENGINE = InnoDB;

-- What each group may see. 0 is everyone else. Without a row it is as it
-- comes.
CREATE TABLE friendship_rules (
    account_id INT UNSIGNED NOT NULL,
    of_group TINYINT UNSIGNED NOT NULL,
    shows_characters BOOLEAN NOT NULL,
    shows_account BOOLEAN NOT NULL,
    allows_inspection BOOLEAN NOT NULL,
    PRIMARY KEY (account_id, of_group)
) ENGINE = InnoDB;

-- Badges an account keeps to itself.
CREATE TABLE hidden_badges (
    account_id INT UNSIGNED NOT NULL,
    badge TINYINT UNSIGNED NOT NULL,
    PRIMARY KEY (account_id, badge)
) ENGINE = InnoDB;
