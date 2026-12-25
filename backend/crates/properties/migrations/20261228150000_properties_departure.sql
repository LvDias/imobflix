SET LOCAL lock_timeout = '3s';

-- Of a broker who left an agency. With `leaving_since` nobody writes the property any more, and with
-- `transferred_at` the agency does not read it either. It is not `deleted_at`: the clean-up would erase its files.
ALTER TABLE properties.properties
    ADD COLUMN leaving_since TIMESTAMPTZ,
    ADD COLUMN transferred_at TIMESTAMPTZ,
    ADD CONSTRAINT properties_departure_check CHECK (
        (leaving_since IS NULL OR belongs_to IS NOT DISTINCT FROM 'captor')
        AND (transferred_at IS NULL OR leaving_since IS NOT NULL));

-- What goes with each departure. `left_at` is empty while the property waits for a customer held by a deal.
CREATE TABLE properties.departure_properties (
    workspace_id UUID NOT NULL,
    departure_id UUID NOT NULL,
    property_id UUID NOT NULL,
    left_at TIMESTAMPTZ,
    PRIMARY KEY (workspace_id, property_id),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE INDEX departure_properties_departure_idx ON properties.departure_properties (workspace_id, departure_id);
