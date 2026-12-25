-- Tibia Coins that changed hands in the market, or came back from it. They
-- are of the accounts, which are of the website: what is written here along
-- with a deal is paid there right after, once.
CREATE TABLE market_coins (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    -- These stay here even if the account or the character do not.
    account_id INT UNSIGNED NOT NULL,
    character_id INT UNSIGNED NOT NULL,
    -- Unix time.
    at INT UNSIGNED NOT NULL,
    -- How many the account gets.
    credit INT UNSIGNED NOT NULL,
    -- How many were bought, or sold if negative. Nothing if they came back.
    traded INT NULL,
    -- Gold for each one.
    price BIGINT UNSIGNED NULL,
    -- The offer of the character they were sold from, and what was left of it.
    offer_ends_at INT UNSIGNED NULL,
    offer_number SMALLINT UNSIGNED NULL,
    offer_left SMALLINT UNSIGNED NULL,
    is_paid BOOLEAN NOT NULL DEFAULT FALSE,
    -- The line shown to the player, in the website.
    history_id INT UNSIGNED NULL,
    KEY market_coins_paid (is_paid),
    KEY market_coins_history (history_id),
    KEY market_coins_offer (offer_ends_at, offer_number)
) ENGINE = InnoDB;
