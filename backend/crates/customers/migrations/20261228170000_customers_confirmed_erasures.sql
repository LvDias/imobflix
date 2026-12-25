SET LOCAL lock_timeout = '3s';

-- What whoever asked to erase a customer saw that would leave of the properties. Per customer, and only while
-- a request about the whole customer is open. Of another module: no foreign key to the items.
CREATE TABLE customers.confirmed_erasures (
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('property', 'authorization', 'rental_file')),
    item_id UUID NOT NULL,
    PRIMARY KEY (workspace_id, contact_id, kind, item_id),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id)
);
