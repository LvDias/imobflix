SET LOCAL lock_timeout = '3s';

-- The logo drawn on the photos of an account: docs/product/photo-logo.md.
CREATE TABLE properties.photo_logos (
    workspace_id UUID PRIMARY KEY,
    -- Goes up with every change, and is in the name of the versions of each photo.
    version INTEGER NOT NULL CHECK (version > 0),
    -- Without one, it was removed: the version stays, so that no name of a file is ever used again.
    storage_key TEXT UNIQUE CHECK (storage_key <> ''),
    updated_at TIMESTAMPTZ NOT NULL
);

-- Zero in every photo that exists, which is up to date while its account has no line above.
ALTER TABLE properties.photos
    -- The version of the logo in the files that the photo shows.
    ADD COLUMN logo_version INTEGER NOT NULL DEFAULT 0 CHECK (logo_version >= 0),
    -- The last one that began to be drawn on it, which counts its own tries.
    ADD COLUMN logo_started INTEGER NOT NULL DEFAULT 0 CHECK (logo_started >= 0),
    -- The last one that ended, drawn or given up.
    ADD COLUMN logo_ended INTEGER NOT NULL DEFAULT 0 CHECK (logo_ended >= 0);

CREATE INDEX photos_logo_idx ON properties.photos (workspace_id, logo_ended)
    WHERE status = 'ready' AND floor_plan_id IS NULL;
