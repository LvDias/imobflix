SET LOCAL lock_timeout = '3s';

ALTER TABLE properties.properties ADD COLUMN photos_version BIGINT NOT NULL DEFAULT 1 CHECK (photos_version > 0);

CREATE TABLE properties.photos (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    file_id UUID NOT NULL UNIQUE,
    action_id UUID NOT NULL,
    sent_by_member_id UUID NOT NULL,
    batch_id UUID NOT NULL,
    batch_place SMALLINT NOT NULL CHECK (batch_place > 0),
    position SMALLINT NOT NULL CHECK (position > 0),
    status TEXT NOT NULL CHECK (status IN ('preparing', 'ready', 'failed')),
    caption TEXT CHECK (char_length(caption) BETWEEN 1 AND 120),
    content_type TEXT NOT NULL CHECK (content_type IN ('image/jpeg', 'image/png', 'image/webp')),
    sha256 BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
    size_bytes BIGINT NOT NULL CHECK (size_bytes > 0),
    versions_bytes BIGINT NOT NULL CHECK (versions_bytes >= 0),
    version_widths INTEGER[] NOT NULL,
    version_heights INTEGER[] NOT NULL,
    attempts SMALLINT NOT NULL CHECK (attempts >= 0),
    next_attempt_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id),
    CONSTRAINT photos_position_unique UNIQUE (workspace_id, property_id, position) DEFERRABLE INITIALLY DEFERRED,
    CONSTRAINT photos_action_unique UNIQUE (workspace_id, property_id, sent_by_member_id, action_id),
    CONSTRAINT photos_content_unique UNIQUE (workspace_id, property_id, sha256),
    CHECK (cardinality(version_widths) = cardinality(version_heights)),
    CHECK ((status = 'ready') = (cardinality(version_widths) > 0))
);

CREATE INDEX photos_preparing_idx ON properties.photos (next_attempt_at, id) WHERE status = 'preparing';
