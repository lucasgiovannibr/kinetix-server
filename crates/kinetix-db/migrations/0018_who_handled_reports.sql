-- Who of the staff was done with a report. The name stays even if the
-- character does not.
ALTER TABLE reports
    ADD COLUMN handled_by_id INT UNSIGNED NULL,
    ADD COLUMN handled_by_name VARCHAR(29) NULL;
