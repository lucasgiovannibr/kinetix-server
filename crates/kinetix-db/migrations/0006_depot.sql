-- What is not on the body: the boxes of the depot and the inbox. Only the
-- outermost item has it; what is inside goes with its container.
ALTER TABLE items
    -- NULL when worn or inside an item, 1 to 20 for a box of the depot and
    -- 100 for the inbox.
    ADD COLUMN kept_in TINYINT UNSIGNED NULL AFTER container_id;

-- Units of common items kept in the supply stash.
CREATE TABLE character_stash (
    character_id INT UNSIGNED NOT NULL,
    type_id SMALLINT UNSIGNED NOT NULL,
    amount INT UNSIGNED NOT NULL,
    PRIMARY KEY (character_id, type_id),
    CONSTRAINT character_stash_character FOREIGN KEY (character_id)
        REFERENCES characters (id) ON DELETE CASCADE
) ENGINE = InnoDB;

-- Number of the last save written. When the connection breaks at the end of
-- one, it tells whether it was written, so that nothing is delivered twice.
ALTER TABLE server_runs ADD COLUMN saves BIGINT UNSIGNED NOT NULL DEFAULT 0;
