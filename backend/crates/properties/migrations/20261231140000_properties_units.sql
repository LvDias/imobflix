SET LOCAL lock_timeout = '3s';

-- Only the ones that the broker is working on. The official situation is of the developer.
CREATE TABLE properties.units (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    development_id UUID NOT NULL,
    floor_plan_id UUID NOT NULL,
    action_id UUID NOT NULL,
    added_by_member_id UUID NOT NULL,
    block TEXT CHECK (char_length(block) BETWEEN 1 AND 50),
    number TEXT NOT NULL CHECK (char_length(number) BETWEEN 1 AND 50),
    floor TEXT CHECK (char_length(floor) BETWEEN 1 AND 50),
    block_key TEXT NOT NULL GENERATED ALWAYS AS (properties.search_key(coalesce(block, ''))) STORED,
    number_key TEXT NOT NULL GENERATED ALWAYS AS (properties.search_key(number)) STORED,
    price_cents BIGINT CHECK (price_cents > 0),
    sold_at TIMESTAMPTZ,
    checked_on DATE NOT NULL,
    version BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL,
    deleted_at TIMESTAMPTZ,
    removed_by_member_id UUID,
    CONSTRAINT units_action_unique UNIQUE (workspace_id, action_id),
    UNIQUE (workspace_id, id),
    CHECK ((deleted_at IS NULL) = (removed_by_member_id IS NULL)),
    FOREIGN KEY (workspace_id, development_id) REFERENCES properties.developments (workspace_id, id),
    FOREIGN KEY (workspace_id, development_id, floor_plan_id) REFERENCES properties.floor_plans (workspace_id, development_id, id)
);

CREATE UNIQUE INDEX units_number_unique ON properties.units (workspace_id, development_id, block_key, number_key) WHERE deleted_at IS NULL;

-- Expired is read from ends_at, never stored. deal_id is of customers, without a foreign key, and leaves when the
-- customer of the deal is anonymized: an open reservation stays, and asks for an answer.
CREATE TABLE properties.unit_reservations (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    unit_id UUID NOT NULL,
    deal_id UUID,
    action_id UUID NOT NULL,
    reserved_by_member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    ends_at TIMESTAMPTZ NOT NULL,
    closed_at TIMESTAMPTZ,
    closed_as TEXT CHECK (closed_as IN ('released', 'replaced', 'sold')),
    CONSTRAINT unit_reservations_action_unique UNIQUE (workspace_id, action_id),
    CHECK ((closed_at IS NULL) = (closed_as IS NULL)),
    FOREIGN KEY (workspace_id, unit_id) REFERENCES properties.units (workspace_id, id)
);

CREATE UNIQUE INDEX unit_reservations_open_unit_unique ON properties.unit_reservations (workspace_id, unit_id) WHERE closed_at IS NULL;
CREATE UNIQUE INDEX unit_reservations_open_deal_unique ON properties.unit_reservations (workspace_id, deal_id) WHERE closed_at IS NULL;
CREATE INDEX unit_reservations_deal_idx ON properties.unit_reservations (workspace_id, deal_id);

-- Never the id of a deal, because nothing here is erased with a customer.
CREATE TABLE properties.unit_history (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    unit_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('added', 'changed', 'checked', 'reserved', 'renewed', 'released', 'replaced', 'sold', 'sale_undone', 'removed', 'restored')),
    from_ends_at TIMESTAMPTZ,
    to_ends_at TIMESTAMPTZ,
    changed_by_member_id UUID NOT NULL,
    changed_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, unit_id) REFERENCES properties.units (workspace_id, id)
);

CREATE INDEX unit_history_idx ON properties.unit_history (workspace_id, unit_id, changed_at DESC, id DESC);
