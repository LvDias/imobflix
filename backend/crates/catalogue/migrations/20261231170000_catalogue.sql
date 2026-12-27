CREATE SCHEMA IF NOT EXISTS catalogue;

-- Who accepted the rules, with the number that only the other side of a request reads.
CREATE TABLE catalogue.participants (
    workspace_id UUID PRIMARY KEY,
    partner_whatsapp TEXT NOT NULL CHECK (partner_whatsapp ~ '^\+[1-9][0-9]{7,14}$'),
    rules_version SMALLINT NOT NULL CHECK (rules_version > 0),
    rules_accepted_at TIMESTAMPTZ NOT NULL,
    rules_accepted_by_member_id UUID NOT NULL,
    version BIGINT NOT NULL CHECK (version > 0)
);

-- One row for two accounts. The address is never here: it is read from the property at each opening.
CREATE TABLE catalogue.address_requests (
    id UUID PRIMARY KEY,
    action_id UUID NOT NULL,
    offer_id UUID NOT NULL,
    property_code INTEGER NOT NULL CHECK (property_code > 0),
    captor_workspace_id UUID NOT NULL,
    -- Null: that account was erased, and the captor keeps to whom the address was given.
    asker_workspace_id UUID,
    asked_by_member_id UUID,
    asker_name TEXT NOT NULL,
    asker_creci TEXT NOT NULL,
    asker_whatsapp TEXT CHECK (asker_whatsapp ~ '^\+[1-9][0-9]{7,14}$'),
    reason TEXT NOT NULL CHECK (reason IN ('customer', 'visit', 'evaluation')),
    status TEXT NOT NULL CHECK (status IN ('open', 'released', 'refused', 'withdrawn', 'cancelled', 'ended')),
    asked_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    answered_at TIMESTAMPTZ,
    answered_by_member_id UUID,
    owner_agreed_version SMALLINT CHECK (owner_agreed_version > 0),
    released_until DATE,
    -- The three numbers of when it was asked: the address only opens while none of them went up.
    reader_epoch BIGINT NOT NULL,
    captor_epoch BIGINT NOT NULL,
    asker_epoch BIGINT NOT NULL,
    ended_at TIMESTAMPTZ,
    end_cause TEXT CHECK (end_cause IN ('captor', 'offer_closed', 'authorization_or_owner', 'address', 'audience',
        'participation', 'account_erased', 'restore', 'date')),
    captor_seen_at TIMESTAMPTZ,
    asker_seen_at TIMESTAMPTZ,
    version BIGINT NOT NULL CHECK (version > 0),
    CONSTRAINT address_requests_two_accounts CHECK (captor_workspace_id <> asker_workspace_id),
    CONSTRAINT address_requests_asker_is_whole
        CHECK ((asker_workspace_id IS NULL) = (asked_by_member_id IS NULL)),
    CONSTRAINT address_requests_live_has_asker
        CHECK (asker_workspace_id IS NOT NULL OR status NOT IN ('open', 'released')),
    CONSTRAINT address_requests_whatsapp_only_while_live
        CHECK (asker_whatsapp IS NULL OR status IN ('open', 'released')),
    CONSTRAINT address_requests_expires_after_asked CHECK (expires_at > asked_at),
    CONSTRAINT address_requests_released_is_whole CHECK (
        status NOT IN ('released', 'ended')
        OR num_nulls(answered_at, answered_by_member_id, owner_agreed_version, released_until) = 0
    ),
    CONSTRAINT address_requests_refused_has_answer CHECK (status <> 'refused' OR answered_at IS NOT NULL),
    CONSTRAINT address_requests_release_is_short CHECK (
        released_until IS NULL
        OR answered_at IS NOT NULL
        AND released_until BETWEEN (answered_at AT TIME ZONE 'America/Sao_Paulo')::date
            AND (answered_at AT TIME ZONE 'America/Sao_Paulo')::date + 30
    ),
    CONSTRAINT address_requests_end_has_cause
        CHECK ((status IN ('cancelled', 'ended')) = (end_cause IS NOT NULL)),
    CONSTRAINT address_requests_end_has_day
        CHECK (CASE WHEN status IN ('open', 'released') THEN ended_at IS NULL
                    WHEN status IN ('cancelled', 'ended') THEN ended_at IS NOT NULL ELSE true END),
    CONSTRAINT address_requests_action_key UNIQUE (asker_workspace_id, action_id)
);

CREATE UNIQUE INDEX address_requests_live_key ON catalogue.address_requests (offer_id, asker_workspace_id)
    WHERE status IN ('open', 'released');
CREATE INDEX address_requests_captor_idx ON catalogue.address_requests (captor_workspace_id, asked_at DESC, id DESC);

CREATE TABLE catalogue.address_openings (
    request_id UUID NOT NULL REFERENCES catalogue.address_requests (id),
    opened_on DATE NOT NULL,
    opened_by_member_id UUID,
    PRIMARY KEY (request_id, opened_on)
);

CREATE TABLE catalogue.readings (
    workspace_id UUID NOT NULL,
    offer_id UUID NOT NULL,
    read_on DATE NOT NULL,
    member_id UUID NOT NULL,
    first_read_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (workspace_id, offer_id, read_on)
);

CREATE TABLE catalogue.showings (
    workspace_id UUID NOT NULL,
    offer_id UUID NOT NULL,
    shown_on DATE NOT NULL,
    PRIMARY KEY (workspace_id, offer_id, shown_on)
);

CREATE TABLE catalogue.daily_totals (
    workspace_id UUID NOT NULL,
    day DATE NOT NULL,
    pages INTEGER NOT NULL CHECK (pages >= 0),
    shown INTEGER NOT NULL CHECK (shown >= 0),
    opened INTEGER NOT NULL CHECK (opened >= 0),
    PRIMARY KEY (workspace_id, day)
);

-- Only Imobflix writes it, outside the API, which reads it and has no permission to change it.
CREATE TABLE catalogue.blocks (
    workspace_id UUID PRIMARY KEY,
    blocked_at TIMESTAMPTZ NOT NULL
);
