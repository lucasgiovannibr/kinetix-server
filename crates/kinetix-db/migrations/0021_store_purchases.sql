-- What was bought in the store with coins, which are of the website.
--
-- Coins leave the account before the product is given. A purchase is only
-- delivered when the character is saved with what it bought: those that were
-- not when the server starts are given back.
CREATE TABLE store_purchases (
    -- Chosen by the server, which has to know it even if the answer is lost.
    id BIGINT UNSIGNED NOT NULL PRIMARY KEY,
    -- All of these stay here even if the account or the character do not.
    account_id INT UNSIGNED NOT NULL,
    character_id INT UNSIGNED NOT NULL,
    product VARCHAR(128) NOT NULL,
    -- How many coins of each kind were taken.
    regular INT UNSIGNED NOT NULL,
    transferable INT UNSIGNED NOT NULL,
    -- 0 paid, 1 delivered, 2 given back.
    state TINYINT UNSIGNED NOT NULL,
    -- The line shown to the player, in the website.
    history_id INT UNSIGNED NOT NULL,
    created_at DATETIME NOT NULL DEFAULT (UTC_TIMESTAMP()),
    KEY store_purchases_state (state),
    KEY store_purchases_account (account_id, created_at)
) ENGINE = InnoDB DEFAULT CHARSET = utf8mb4;
