-- Offers to sell or buy. What is offered already left who offers it.
CREATE TABLE market_offers (
    -- The client knows an offer by when it ends, in Unix time, and by a
    -- number among those that end in the same second.
    ends_at INT UNSIGNED NOT NULL,
    number SMALLINT UNSIGNED NOT NULL,
    character_id INT UNSIGNED NOT NULL,
    sells BOOLEAN NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    tier TINYINT UNSIGNED NOT NULL,
    amount SMALLINT UNSIGNED NOT NULL,
    -- Of each one.
    price BIGINT UNSIGNED NOT NULL,
    anonymous BOOLEAN NOT NULL,
    PRIMARY KEY (ends_at, number),
    KEY market_offers_character (character_id)
) ENGINE = InnoDB;

-- What came of the offers of the last month.
CREATE TABLE market_deals (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    character_id INT UNSIGNED NOT NULL,
    at INT UNSIGNED NOT NULL,
    sells BOOLEAN NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    tier TINYINT UNSIGNED NOT NULL,
    amount SMALLINT UNSIGNED NOT NULL,
    price BIGINT UNSIGNED NOT NULL,
    -- 0: cancelled; 1: its time ended; 2: someone accepted the offer of the
    -- character; 3: the character accepted the offer of someone.
    ended TINYINT UNSIGNED NOT NULL,
    KEY market_deals_at (at)
) ENGINE = InnoDB;

ALTER TABLE world ADD COLUMN market_imported_at DATETIME NULL;
