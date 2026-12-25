SET LOCAL lock_timeout = '3s';

CREATE TABLE properties.documents (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('registry_record', 'property_tax', 'floor_plan', 'other')),
    file_name TEXT NOT NULL,
    storage_key TEXT NOT NULL UNIQUE,
    content_type TEXT NOT NULL CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png', 'image/webp')),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    sent_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

CREATE INDEX documents_property_idx ON properties.documents (workspace_id, property_id, created_at DESC, id);
