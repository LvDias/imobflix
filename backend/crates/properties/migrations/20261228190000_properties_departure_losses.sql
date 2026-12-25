SET LOCAL lock_timeout = '3s';

-- As in customers.departure_losses, of a property: the operation decided to go on without a file that is nowhere, or
-- that the agency gave by hand. Ids and the name of who decided. The agency does not read it: it would tell what waits.
CREATE TABLE properties.departure_losses (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    property_id UUID NOT NULL,
    -- The original photo, document, authorization or file of a rental, as of_id in departure_package_files.
    file_id UUID NOT NULL,
    reason TEXT NOT NULL CHECK (reason IN ('lost', 'by_hand')),
    decided_by TEXT NOT NULL CHECK (char_length(decided_by) BETWEEN 1 AND 100),
    decided_at TIMESTAMPTZ NOT NULL,
    -- Undone, used, or the file was found or delivered.
    ended_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX departure_losses_once_idx ON properties.departure_losses (workspace_id, property_id, file_id)
    WHERE ended_at IS NULL;
