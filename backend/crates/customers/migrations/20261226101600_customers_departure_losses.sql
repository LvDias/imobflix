SET LOCAL lock_timeout = '3s';

-- A file of who left that is nowhere, or that the agency gave by hand: the operation decided to go on without
-- it. One line for each file. Who already arrived has no list of files any more, so the line has how many.
-- Ids and the name of who decided, never of a customer. The agency does not read it: it would tell who waits.
CREATE TABLE customers.departure_losses (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    document_id UUID,
    files INT NOT NULL CHECK (files > 0),
    reason TEXT NOT NULL CHECK (reason IN ('lost', 'by_hand')),
    decided_by TEXT NOT NULL CHECK (char_length(decided_by) BETWEEN 1 AND 100),
    decided_at TIMESTAMPTZ NOT NULL,
    -- Undone, or the file was found or delivered.
    ended_at TIMESTAMPTZ,
    CONSTRAINT departure_losses_one_line_a_file CHECK (document_id IS NULL OR files = 1),
    FOREIGN KEY (workspace_id, departure_id) REFERENCES customers.departures (workspace_id, id)
);
CREATE UNIQUE INDEX departure_losses_once_idx ON customers.departure_losses (departure_id, contact_id, document_id)
    WHERE ended_at IS NULL AND document_id IS NOT NULL;
CREATE INDEX departure_losses_contact_idx ON customers.departure_losses (departure_id, contact_id) WHERE ended_at IS NULL;
