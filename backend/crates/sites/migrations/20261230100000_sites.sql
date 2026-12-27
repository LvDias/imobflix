-- The public site of a broker: how it looks, whether it is on, and its addresses. The properties that it shows live with the
-- properties, and the form with the customers.
CREATE TABLE sites.sites (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL UNIQUE,
    user_id UUID NOT NULL,
    is_on BOOLEAN NOT NULL,
    headline TEXT CHECK (char_length(headline) BETWEEN 1 AND 120),
    accent TEXT NOT NULL CHECK (accent IN ('black', 'gray', 'red', 'orange', 'mustard', 'green', 'blue', 'purple', 'pink')),
    -- How the pages are arranged: the blocks of the product, their order and size. Never a text, HTML, CSS or a script.
    -- Null: the first ready template. The color is in "accent".
    look JSONB CHECK (look IS NULL OR (
        jsonb_typeof(look) = 'object'
        AND jsonb_typeof(look -> 'format') IS NOT DISTINCT FROM 'number'
        AND NOT look ? 'accent'
        AND octet_length(look::text) <= 8192
    )),
    -- The one before the last change, with its color, to go back once.
    previous_look JSONB CHECK (previous_look IS NULL OR (
        jsonb_typeof(previous_look) = 'object'
        AND jsonb_typeof(previous_look -> 'format') IS NOT DISTINCT FROM 'number'
        AND jsonb_typeof(previous_look -> 'accent') IS NOT DISTINCT FROM 'string'
        AND octet_length(previous_look::text) <= 8192
    )),
    whatsapp TEXT CHECK (whatsapp ~ '^\+[1-9][0-9]{7,14}$'),
    portrait_key UUID UNIQUE,
    portrait_source TEXT,
    portrait_sizes JSONB NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(portrait_sizes) = 'array'),
    -- When each address was replaced by another one, in the last 365 days. The first choice is not here.
    address_changes TIMESTAMPTZ[] NOT NULL DEFAULT '{}',
    turned_on_at TIMESTAMPTZ,
    -- Empty in one that was never on. A restore of the backup turns off the ones that it cannot check.
    off_reason TEXT CHECK (off_reason IN ('broker', 'restore')),
    version BIGINT NOT NULL CHECK (version >= 1),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    CHECK ((portrait_key IS NULL) = (portrait_source IS NULL)),
    CHECK (is_on = (turned_on_at IS NOT NULL)),
    CHECK (NOT is_on OR off_reason IS NULL),
    UNIQUE (id, workspace_id)
);

-- One that a site had is never given to another one: the row stays and leads to the current address.
CREATE TABLE sites.addresses (
    address TEXT PRIMARY KEY
        CHECK (address ~ '^[a-z0-9]+(-[a-z0-9]+)*$' AND address ~ '[a-z]' AND char_length(address) BETWEEN 3 AND 40),
    site_id UUID NOT NULL,
    workspace_id UUID NOT NULL,
    is_current BOOLEAN NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (site_id, workspace_id) REFERENCES sites.sites (id, workspace_id)
);

CREATE UNIQUE INDEX addresses_current_idx ON sites.addresses (site_id) WHERE is_current;
CREATE INDEX addresses_site_idx ON sites.addresses (site_id);

-- What is left of the addresses of an account that was erased: a hash with a key, so that nobody else gets them.
CREATE TABLE sites.retired_addresses (
    address_hash BYTEA PRIMARY KEY,
    retired_at TIMESTAMPTZ NOT NULL
);

-- The templates that an account made. The site keeps a copy of the one it uses, so changing or deleting one here changes no site.
CREATE TABLE sites.templates (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60 AND name = btrim(name)),
    look JSONB NOT NULL CHECK (
        jsonb_typeof(look) = 'object'
        AND jsonb_typeof(look -> 'format') IS NOT DISTINCT FROM 'number'
        AND jsonb_typeof(look -> 'accent') IS NOT DISTINCT FROM 'string'
        AND octet_length(look::text) <= 8192
    ),
    version BIGINT NOT NULL CHECK (version >= 1),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE UNIQUE INDEX templates_name_idx ON sites.templates (workspace_id, lower(name));
