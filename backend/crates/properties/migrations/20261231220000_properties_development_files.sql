SET LOCAL lock_timeout = '3s';

-- What the developer sent: nobody's data.
CREATE TABLE properties.development_files (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('book', 'price_list', 'specifications', 'other')),
    file_name TEXT NOT NULL,
    storage_key TEXT NOT NULL UNIQUE,
    content_type TEXT NOT NULL CHECK (content_type IN ('application/pdf', 'image/jpeg', 'image/png', 'image/webp')),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    sent_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, development_id) REFERENCES properties.developments (workspace_id, id)
);

CREATE INDEX development_files_idx ON properties.development_files (workspace_id, development_id, created_at DESC, id DESC);
