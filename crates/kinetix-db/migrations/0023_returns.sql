-- Accounts that came back after a long time. The premium they get is of the
-- website and is added along with the row; the rest goes to one character and
-- is given once it is saved.
CREATE TABLE returns (
    id BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
    -- These stay here even if the account or the character do not.
    account_id INT UNSIGNED NOT NULL,
    -- The first character it came back with.
    character_id INT UNSIGNED NOT NULL,
    -- Unix times.
    last_seen_at INT UNSIGNED NOT NULL,
    at INT UNSIGNED NOT NULL,
    premium_days SMALLINT UNSIGNED NOT NULL,
    -- Whether the character has its part.
    is_given BOOLEAN NOT NULL DEFAULT FALSE,
    KEY returns_account (account_id)
) ENGINE = InnoDB;
