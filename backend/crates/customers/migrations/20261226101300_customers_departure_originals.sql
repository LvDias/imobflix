SET LOCAL lock_timeout = '3s';

-- When the copy of the agency was erased by its term (criterion 74), and not because someone asked:
-- the customer reads as erased everywhere, and what they shared with another one may still go.
ALTER TABLE customers.departure_contacts ADD COLUMN original_erased_at TIMESTAMPTZ,
    ADD CONSTRAINT departure_contacts_original_after_leaving CHECK (original_erased_at IS NULL OR left_at IS NOT NULL);
