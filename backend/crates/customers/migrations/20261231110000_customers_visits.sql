-- A visit is a follow-up with a mark. The property lives in another module, so its id has no foreign key.
SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.follow_ups
    ADD COLUMN is_visit BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN property_id UUID,
    ADD COLUMN note TEXT CHECK (char_length(note) BETWEEN 1 AND 500),
    ADD CONSTRAINT follow_ups_only_a_visit_has_them CHECK (is_visit OR (property_id IS NULL AND note IS NULL));
