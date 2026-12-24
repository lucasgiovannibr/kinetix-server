-- What changes about a house. Its name, size, rent and so on come from the
-- map. The state is not written down because it follows from the rest: without
-- an owner it is auctioned; with one and an offer, it is being handed over;
-- with only a date, the owner is leaving.
CREATE TABLE houses (
    id INT UNSIGNED NOT NULL PRIMARY KEY,
    -- Characters are not referenced: one that is deleted leaves its houses the
    -- next time the server starts.
    owner_id INT UNSIGNED NULL,
    -- The guild of a guildhall, which goes to whoever leads it.
    guild_id INT UNSIGNED NULL,
    paid_until BIGINT UNSIGNED NOT NULL DEFAULT 0,
    warnings TINYINT UNSIGNED NOT NULL DEFAULT 0,
    guests TEXT NOT NULL,
    subowners TEXT NOT NULL,
    -- Unix time when the auction ends or the owner leaves.
    due BIGINT UNSIGNED NOT NULL DEFAULT 0,
    -- The best bid, or who gets the house from its owner.
    offer_by INT UNSIGNED NULL,
    offer_price BIGINT UNSIGNED NOT NULL DEFAULT 0,
    -- What was already taken from who pays, besides the first rent.
    offer_limit BIGINT UNSIGNED NOT NULL DEFAULT 0,
    -- The guild that pays; NULL when it is the character.
    offer_guild INT UNSIGNED NULL,
    offer_accepted BOOLEAN NOT NULL DEFAULT FALSE,
    KEY houses_owner (owner_id)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

CREATE TABLE house_doors (
    house_id INT UNSIGNED NOT NULL,
    door TINYINT UNSIGNED NOT NULL,
    guests TEXT NOT NULL,
    PRIMARY KEY (house_id, door),
    CONSTRAINT house_doors_house FOREIGN KEY (house_id)
        REFERENCES houses (id) ON DELETE CASCADE
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;

-- Accounts that did not pay a rent cannot get another house for a while.
CREATE TABLE house_debts (
    account_id INT UNSIGNED NOT NULL PRIMARY KEY,
    ends_at BIGINT UNSIGNED NOT NULL
) ENGINE = InnoDB;

-- Items on the floor of a house are in the same table as those of characters:
-- so the number of an item cannot be in both.
ALTER TABLE items
    MODIFY COLUMN character_id INT UNSIGNED NULL,
    ADD COLUMN house_id INT UNSIGNED NULL AFTER character_id,
    -- The tile, for what lies on the floor.
    ADD COLUMN x SMALLINT UNSIGNED NULL,
    ADD COLUMN y SMALLINT UNSIGNED NULL,
    ADD COLUMN z TINYINT UNSIGNED NULL,
    ADD KEY items_house (house_id),
    ADD CONSTRAINT items_house FOREIGN KEY (house_id) REFERENCES houses (id),
    ADD CONSTRAINT items_one_holder CHECK ((character_id IS NULL) <> (house_id IS NULL));

ALTER TABLE world ADD COLUMN houses_imported_at DATETIME NULL;
