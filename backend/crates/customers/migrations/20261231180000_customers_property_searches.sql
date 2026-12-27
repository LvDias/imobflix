SET LOCAL lock_timeout = '3s';

CREATE FUNCTION customers.search_keys(items TEXT[]) RETURNS TEXT[]
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN ARRAY(SELECT customers.search_key(item) FROM unnest(items) item);

-- What a customer looks for: at most one, apart from the interest that came with a lead, and never a free text.
-- An emptied one keeps its row, so that its version never repeats.
CREATE TABLE customers.property_searches (
    workspace_id UUID NOT NULL,
    contact_id UUID NOT NULL,
    purpose TEXT CHECK (purpose IN ('sale', 'rent')),
    state TEXT,
    city TEXT CHECK (char_length(city) BETWEEN 1 AND 120),
    districts TEXT[] NOT NULL CHECK (cardinality(districts) <= 10),
    categories TEXT[] NOT NULL CHECK (categories <@ ARRAY['apartment', 'studio', 'flat', 'loft', 'penthouse', 'house', 'townhouse', 'condominium_house', 'office', 'store', 'floor_slab', 'commercial_point', 'lot', 'land', 'smallholding', 'country_place', 'farm']),
    bedrooms_from SMALLINT CHECK (bedrooms_from BETWEEN 1 AND 5),
    price_from_cents BIGINT CHECK (price_from_cents > 0),
    price_to_cents BIGINT CHECK (price_to_cents > 0),
    recorded_by_user_id UUID NOT NULL,
    -- Whether somebody other than who recorded it wrote in it: it then never leaves with a broker.
    has_other_author BOOLEAN NOT NULL DEFAULT false,
    updated_at TIMESTAMPTZ NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    city_key TEXT GENERATED ALWAYS AS (customers.search_key(city)) STORED,
    district_keys TEXT[] NOT NULL GENERATED ALWAYS AS (customers.search_keys(districts)) STORED,
    -- Comprar or alugar alone would bring every property of the account.
    is_filled BOOLEAN NOT NULL GENERATED ALWAYS AS (
        num_nonnulls(city, bedrooms_from, price_from_cents, price_to_cents) > 0 OR cardinality(categories) > 0
    ) STORED,
    PRIMARY KEY (workspace_id, contact_id),
    CONSTRAINT property_searches_city_has_state CHECK ((city IS NULL) = (state IS NULL)),
    CONSTRAINT property_searches_district_has_city CHECK (cardinality(districts) = 0 OR city IS NOT NULL),
    CONSTRAINT property_searches_price_has_purpose CHECK (
        purpose IS NOT NULL OR num_nonnulls(price_from_cents, price_to_cents) = 0
    ),
    CONSTRAINT property_searches_price_in_order CHECK (price_from_cents <= price_to_cents),
    FOREIGN KEY (workspace_id, contact_id) REFERENCES customers.contacts (workspace_id, id) ON DELETE CASCADE
);

-- Who looks for a property of one city, and who did not say where.
CREATE INDEX property_searches_city_idx ON customers.property_searches (workspace_id, city_key) WHERE is_filled;
