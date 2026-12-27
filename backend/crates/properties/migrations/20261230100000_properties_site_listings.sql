SET LOCAL lock_timeout = '3s';

-- The public copy of a property, for the site of its broker. The columns after `source_text_hash` follow the property,
-- in the transaction that changes it.
CREATE TABLE properties.site_listings (
    property_id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    code_number INTEGER NOT NULL,
    title TEXT CHECK (char_length(title) BETWEEN 1 AND 200),
    description TEXT CHECK (char_length(description) BETWEEN 1 AND 5000),
    highlight_position SMALLINT CHECK (highlight_position BETWEEN 1 AND 6),
    is_chosen BOOLEAN NOT NULL,
    is_checked BOOLEAN NOT NULL,
    checked_at TIMESTAMPTZ NOT NULL,
    checked_by_member_id UUID NOT NULL,
    -- The photos that the person could see at the check, chosen or not. One that got ready later is not here.
    seen_photo_ids UUID[] NOT NULL,
    source_text_hash BYTEA NOT NULL CHECK (octet_length(source_text_hash) = 32),
    category TEXT NOT NULL,
    sale_price_cents BIGINT,
    accepts_financing BOOLEAN,
    accepts_exchange BOOLEAN,
    rent_cents BIGINT,
    guarantees TEXT[] NOT NULL,
    available_from DATE,
    condominium_fee_cents BIGINT,
    property_tax_cents BIGINT,
    property_tax_period TEXT,
    private_area NUMERIC(14, 4),
    total_area NUMERIC(14, 4),
    bedrooms SMALLINT,
    suites SMALLINT,
    bathrooms SMALLINT,
    parking_spaces SMALLINT,
    rooms SMALLINT,
    floors SMALLINT,
    built_in SMALLINT,
    furnished BOOLEAN,
    private_bathroom BOOLEAN,
    state TEXT NOT NULL,
    city TEXT NOT NULL,
    district TEXT NOT NULL,
    published_at TIMESTAMPTZ NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL,
    version BIGINT NOT NULL CHECK (version > 0),
    UNIQUE (workspace_id, property_id),
    CONSTRAINT site_listings_code_unique UNIQUE (workspace_id, code_number),
    CONSTRAINT site_listings_highlight_unique UNIQUE (workspace_id, highlight_position) DEFERRABLE INITIALLY DEFERRED,
    CHECK (highlight_position IS NULL OR is_chosen),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);

-- `public_key` is the only name of a photo outside, and says nothing of it.
CREATE TABLE properties.site_listing_photos (
    public_key UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    photo_id UUID NOT NULL UNIQUE REFERENCES properties.photos (id) ON DELETE CASCADE,
    caption TEXT CHECK (char_length(caption) BETWEEN 1 AND 120),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.site_listings (workspace_id, property_id) ON DELETE CASCADE
);

CREATE INDEX site_listing_photos_property_idx ON properties.site_listing_photos (workspace_id, property_id);
