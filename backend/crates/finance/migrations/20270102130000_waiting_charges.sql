SET LOCAL lock_timeout = '3s';

-- The entries that a charge left waiting, read with the list of charges and before each change of one.
CREATE INDEX entries_waiting_charge_idx ON finance.entries (origin_id)
    WHERE origin = 'charge' AND status = 'pending' AND card_id IS NULL AND deleted_at IS NULL;
