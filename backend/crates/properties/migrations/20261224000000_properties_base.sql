CREATE SCHEMA IF NOT EXISTS properties;

CREATE FUNCTION properties.search_key(value TEXT) RETURNS TEXT
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN btrim(regexp_replace(lower(regexp_replace(normalize(value, NFKD), '[\u0300-\u036f]', '', 'g')), '\s+', ' ', 'g'));

CREATE TABLE properties.code_counters (
    workspace_id UUID PRIMARY KEY,
    last_number INTEGER NOT NULL CHECK (last_number > 0)
);

CREATE TABLE properties.properties (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    action_id UUID NOT NULL,
    code_number INTEGER NOT NULL CHECK (code_number > 0),
    registered_by_member_id UUID NOT NULL,
    purpose TEXT NOT NULL CHECK (purpose IN ('sale', 'rent', 'sale_and_rent')),
    category TEXT NOT NULL CHECK (category IN ('apartment', 'studio', 'flat', 'loft', 'penthouse', 'house', 'townhouse', 'condominium_house', 'office', 'store', 'floor_slab', 'commercial_point', 'lot', 'land', 'smallholding', 'country_place', 'farm')),
    status TEXT NOT NULL CHECK (status IN ('available', 'reserved', 'sold', 'rented', 'off_market')),
    title TEXT NOT NULL CHECK (char_length(title) BETWEEN 1 AND 200),
    title_is_manual BOOLEAN NOT NULL,
    sale_price_cents BIGINT CHECK (sale_price_cents > 0),
    accepts_financing BOOLEAN,
    accepts_exchange BOOLEAN,
    rent_cents BIGINT CHECK (rent_cents > 0),
    guarantees TEXT[] NOT NULL CHECK (guarantees <@ ARRAY['deposit', 'guarantor', 'rent_insurance', 'capitalization_bond', 'investment_fund_shares']),
    available_from DATE,
    condominium_fee_cents BIGINT CHECK (condominium_fee_cents >= 0),
    property_tax_cents BIGINT CHECK (property_tax_cents >= 0),
    property_tax_period TEXT CHECK (property_tax_period IN ('monthly', 'yearly')),
    private_area NUMERIC(14, 4) CHECK (private_area > 0),
    total_area NUMERIC(14, 4) CHECK (total_area > 0),
    bedrooms SMALLINT CHECK (bedrooms >= 0),
    suites SMALLINT CHECK (suites >= 0),
    bathrooms SMALLINT CHECK (bathrooms >= 0),
    parking_spaces SMALLINT CHECK (parking_spaces >= 0),
    rooms SMALLINT CHECK (rooms >= 0),
    floors SMALLINT CHECK (floors >= 0),
    floor SMALLINT,
    built_in SMALLINT,
    furnished BOOLEAN,
    private_bathroom BOOLEAN,
    condominium_name TEXT,
    state TEXT NOT NULL,
    city TEXT NOT NULL,
    district TEXT NOT NULL,
    zip_code TEXT,
    street TEXT,
    street_number TEXT,
    complement TEXT,
    block TEXT,
    unit TEXT,
    reference_points TEXT[] NOT NULL CHECK (cardinality(reference_points) <= 3),
    description TEXT,
    private_notes TEXT,
    search_text TEXT NOT NULL GENERATED ALWAYS AS (properties.search_key(title || ' ' || coalesce(condominium_name, ''))) STORED,
    version BIGINT NOT NULL CHECK (version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    removed_by_member_id UUID,
    UNIQUE (workspace_id, id),
    CONSTRAINT properties_code_unique UNIQUE (workspace_id, code_number),
    CONSTRAINT properties_action_unique UNIQUE (workspace_id, action_id),
    CHECK ((property_tax_cents IS NULL) = (property_tax_period IS NULL)),
    CHECK ((deleted_at IS NULL) = (removed_by_member_id IS NULL)),
    CHECK (suites IS NULL OR bedrooms IS NULL OR suites <= bedrooms),
    CHECK (status <> 'sold' OR purpose <> 'rent'),
    CHECK (status <> 'rented' OR purpose <> 'sale')
);

CREATE INDEX properties_updated_idx ON properties.properties (workspace_id, updated_at DESC, id) WHERE deleted_at IS NULL;
CREATE INDEX properties_address_idx ON properties.properties (workspace_id, zip_code) WHERE deleted_at IS NULL;

CREATE TABLE properties.price_changes (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('sale', 'rent')),
    from_cents BIGINT CHECK (from_cents > 0),
    to_cents BIGINT CHECK (to_cents > 0),
    changed_by_member_id UUID NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id),
    CHECK (from_cents IS DISTINCT FROM to_cents)
);

CREATE INDEX price_changes_property_idx ON properties.price_changes (workspace_id, property_id, changed_at DESC, id);

CREATE TABLE properties.history (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('registered', 'updated', 'status_changed', 'removed', 'restored')),
    from_status TEXT,
    to_status TEXT,
    sections TEXT[] NOT NULL CHECK (sections <@ ARRAY['purpose_and_title', 'prices', 'features', 'location', 'description', 'private_notes']),
    changed_by_member_id UUID NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id),
    CHECK ((kind = 'status_changed') = (from_status IS NOT NULL AND to_status IS NOT NULL)),
    CHECK ((kind = 'updated') = (cardinality(sections) > 0))
);

CREATE INDEX history_property_idx ON properties.history (workspace_id, property_id, changed_at DESC, id);
