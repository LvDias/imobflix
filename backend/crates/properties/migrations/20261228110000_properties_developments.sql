SET LOCAL lock_timeout = '3s';

-- The same name, ignoring case and accents, is the same developer.
CREATE TABLE properties.developers (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    name_key TEXT NOT NULL GENERATED ALWAYS AS (properties.search_key(name)) STORED,
    version BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL,
    UNIQUE (workspace_id, id),
    CONSTRAINT developers_name_unique UNIQUE (workspace_id, name_key)
);

CREATE TABLE properties.developments (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    action_id UUID NOT NULL,
    developer_id UUID NOT NULL,
    registered_by_member_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 200),
    category TEXT NOT NULL CHECK (category IN ('apartment', 'studio', 'flat', 'loft', 'penthouse', 'house', 'townhouse', 'condominium_house', 'office', 'store', 'floor_slab', 'commercial_point', 'lot', 'land', 'smallholding', 'country_place', 'farm')),
    works TEXT CHECK (works IN ('planned', 'under_construction', 'ready')),
    delivery_month DATE CHECK (extract(day FROM delivery_month) = 1),
    registration_number TEXT,
    differentials TEXT[] NOT NULL DEFAULT '{}' CHECK (cardinality(differentials) <= 3),
    state TEXT NOT NULL,
    city TEXT NOT NULL,
    district TEXT NOT NULL,
    zip_code TEXT,
    street TEXT,
    street_number TEXT,
    complement TEXT,
    reference_points TEXT[] NOT NULL DEFAULT '{}',
    description TEXT,
    private_notes TEXT,
    version BIGINT NOT NULL DEFAULT 1,
    -- Of the floor plans and the price lists.
    catalog_version BIGINT NOT NULL DEFAULT 1,
    photos_version BIGINT NOT NULL DEFAULT 1 CHECK (photos_version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    removed_by_member_id UUID,
    CONSTRAINT developments_action_unique UNIQUE (workspace_id, action_id),
    UNIQUE (workspace_id, id),
    CHECK ((deleted_at IS NULL) = (removed_by_member_id IS NULL)),
    FOREIGN KEY (workspace_id, developer_id) REFERENCES properties.developers (workspace_id, id)
);

CREATE INDEX developments_updated_idx ON properties.developments (workspace_id, updated_at DESC, id DESC) WHERE deleted_at IS NULL;
CREATE INDEX developments_developer_idx ON properties.developments (workspace_id, developer_id);

CREATE TABLE properties.floor_plans (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    action_id UUID NOT NULL,
    added_by_member_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120),
    name_key TEXT NOT NULL GENERATED ALWAYS AS (properties.search_key(name)) STORED,
    category TEXT NOT NULL CHECK (category IN ('apartment', 'studio', 'flat', 'loft', 'penthouse', 'house', 'townhouse', 'condominium_house', 'office', 'store', 'floor_slab', 'commercial_point', 'lot', 'land', 'smallholding', 'country_place', 'farm')),
    private_area NUMERIC(14, 4) CHECK (private_area > 0),
    total_area NUMERIC(14, 4) CHECK (total_area > 0),
    bedrooms SMALLINT CHECK (bedrooms >= 0),
    suites SMALLINT CHECK (suites >= 0),
    bathrooms SMALLINT CHECK (bathrooms >= 0),
    parking_spaces SMALLINT CHECK (parking_spaces >= 0),
    rooms SMALLINT CHECK (rooms >= 0),
    floors SMALLINT CHECK (floors >= 0),
    private_bathroom BOOLEAN,
    availability TEXT NOT NULL CHECK (availability IN ('available', 'few_units', 'unavailable')),
    checked_on DATE NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    photos_version BIGINT NOT NULL DEFAULT 1 CHECK (photos_version > 0),
    created_at TIMESTAMPTZ NOT NULL,
    -- There is no way back: its images are erased.
    deleted_at TIMESTAMPTZ,
    CONSTRAINT floor_plans_action_unique UNIQUE (workspace_id, action_id),
    UNIQUE (workspace_id, development_id, id),
    FOREIGN KEY (workspace_id, development_id) REFERENCES properties.developments (workspace_id, id)
);

CREATE UNIQUE INDEX floor_plans_name_unique ON properties.floor_plans (workspace_id, development_id, name_key) WHERE deleted_at IS NULL;

-- Which one is in force is read from the days, never stored.
CREATE TABLE properties.price_lists (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    action_id UUID NOT NULL,
    starts_on DATE NOT NULL,
    ends_on DATE,
    saved_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT price_lists_action_unique UNIQUE (workspace_id, action_id),
    CONSTRAINT price_lists_first_day_unique UNIQUE (workspace_id, development_id, starts_on),
    UNIQUE (workspace_id, development_id, id),
    CHECK (ends_on >= starts_on),
    FOREIGN KEY (workspace_id, development_id) REFERENCES properties.developments (workspace_id, id)
);

-- development_id is in both keys, so a price is never of a floor plan of another development.
CREATE TABLE properties.price_list_prices (
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    price_list_id UUID NOT NULL,
    floor_plan_id UUID NOT NULL,
    price_cents BIGINT NOT NULL CHECK (price_cents > 0),
    down_payment_cents BIGINT CHECK (down_payment_cents BETWEEN 0 AND price_cents),
    installment_cents BIGINT CHECK (installment_cents >= 0),
    PRIMARY KEY (workspace_id, price_list_id, floor_plan_id),
    FOREIGN KEY (workspace_id, development_id, price_list_id) REFERENCES properties.price_lists (workspace_id, development_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, development_id, floor_plan_id) REFERENCES properties.floor_plans (workspace_id, development_id, id)
);

-- What a correction changed: the price of a floor plan or, without one, the days of the list.
CREATE TABLE properties.price_list_changes (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    price_list_id UUID NOT NULL,
    floor_plan_id UUID,
    from_price_cents BIGINT,
    from_down_payment_cents BIGINT,
    from_installment_cents BIGINT,
    to_price_cents BIGINT,
    to_down_payment_cents BIGINT,
    to_installment_cents BIGINT,
    from_starts_on DATE,
    from_ends_on DATE,
    to_starts_on DATE,
    to_ends_on DATE,
    changed_by_member_id UUID NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL,
    CHECK (CASE WHEN floor_plan_id IS NULL
        THEN num_nonnulls(from_starts_on, to_starts_on) = 2 AND num_nonnulls(from_price_cents, to_price_cents) = 0
        ELSE num_nonnulls(from_starts_on, to_starts_on, from_ends_on, to_ends_on) = 0 AND num_nonnulls(from_price_cents, to_price_cents) > 0
    END),
    FOREIGN KEY (workspace_id, development_id, price_list_id) REFERENCES properties.price_lists (workspace_id, development_id, id) ON DELETE CASCADE,
    FOREIGN KEY (workspace_id, development_id, floor_plan_id) REFERENCES properties.floor_plans (workspace_id, development_id, id)
);

CREATE INDEX price_list_changes_list_idx ON properties.price_list_changes (workspace_id, price_list_id, changed_at DESC);

-- Never a text nor a price. price_list_id has no foreign key, because a list that did not start is erased.
CREATE TABLE properties.development_history (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('registered', 'updated', 'removed', 'restored', 'floor_plan_added', 'floor_plan_changed', 'floor_plan_removed', 'price_list_added', 'price_list_corrected', 'price_list_removed')),
    sections TEXT[] NOT NULL DEFAULT '{}',
    floor_plan_id UUID,
    price_list_id UUID,
    changed_by_member_id UUID NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, development_id) REFERENCES properties.developments (workspace_id, id),
    FOREIGN KEY (workspace_id, development_id, floor_plan_id) REFERENCES properties.floor_plans (workspace_id, development_id, id)
);

CREATE INDEX development_history_idx ON properties.development_history (workspace_id, development_id, changed_at DESC, id DESC);
