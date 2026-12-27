SET LOCAL lock_timeout = '3s';

-- Who of our team may open the area of the team. Only we write it, outside the API, which may only read it.
CREATE TABLE auth.platform_members (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    -- The two steps the person had when we added them. Turning those off deletes their row, so there is no foreign key.
    two_factor_id UUID NOT NULL,
    added_at TIMESTAMPTZ NOT NULL,
    removed_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX platform_members_active_idx ON auth.platform_members (user_id) WHERE removed_at IS NULL;

-- One row for each time that somebody of the team enters the area. It is a record, and is never cleaned.
CREATE TABLE auth.platform_entries (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    session_id UUID NOT NULL,
    entered_at TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    CHECK (expires_at > entered_at AND expires_at <= entered_at + interval '4 hours')
);
CREATE INDEX platform_entries_session_idx ON auth.platform_entries (session_id, expires_at);

-- How the check of the CRECI of each person is now. Who decided has no foreign key: a restore may lose the sign-up of
-- somebody of the team, and must not lose with it who is barred.
CREATE TABLE auth.creci_checks (
    user_id UUID PRIMARY KEY REFERENCES auth.users (id),
    full_name TEXT NOT NULL,
    professional_name TEXT NOT NULL,
    document_type TEXT NOT NULL CHECK (document_type IN ('cpf', 'cnpj')),
    document TEXT NOT NULL,
    creci_number TEXT NOT NULL,
    creci_state TEXT NOT NULL,
    creci_type TEXT NOT NULL CHECK (creci_type IN ('individual', 'company', 'secondary')),
    -- The photo that was there when it was asked, only to compare while it waits.
    card_workspace_id UUID,
    card_key TEXT,
    asked_at TIMESTAMPTZ,
    decision TEXT CHECK (decision IN ('approved', 'refused', 'suspended')),
    reason TEXT CHECK (reason IN (
        'card_unreadable', 'registration_differs', 'name_differs', 'not_found', 'not_active', 'reported', 'other'
    )),
    message TEXT CHECK (char_length(message) BETWEEN 10 AND 300),
    source TEXT CHECK (source IN ('council_search', 'council_certificate', 'council_contact')),
    decided_at TIMESTAMPTZ,
    decided_by_user_id UUID,
    check_again_on DATE,
    -- What depends on the check stays off since then. Only an approval empties it.
    barred_at TIMESTAMPTZ,
    version BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    CHECK (asked_at IS NOT NULL OR decision IS NOT NULL),
    CHECK (decided_by_user_id <> user_id),
    CHECK (num_nonnulls(decided_at, decided_by_user_id) = CASE WHEN decision IS NULL THEN 0 ELSE 2 END),
    CHECK (num_nonnulls(card_workspace_id, card_key) = CASE WHEN asked_at IS NULL THEN 0 ELSE 2 END),
    CHECK ((decision IS NOT DISTINCT FROM 'approved') = (check_again_on IS NOT NULL)),
    CHECK ((decision IS NOT DISTINCT FROM 'approved') = (source IS NOT NULL)),
    CHECK ((coalesce(decision, '') IN ('refused', 'suspended')) = (reason IS NOT NULL)),
    CHECK ((reason IS NOT DISTINCT FROM 'other') = (message IS NOT NULL)),
    CHECK (NOT (decision = 'suspended' AND reason = 'card_unreadable')),
    CHECK (NOT (decision = 'refused' AND reason = 'reported')),
    -- Asking again after an approval is always because the data changed.
    CHECK (decision <> 'approved' OR (barred_at IS NOT NULL) = (asked_at IS NOT NULL)),
    CHECK (decision <> 'suspended' OR barred_at IS NOT NULL),
    CHECK (decision <> 'refused' OR reason = 'card_unreadable' OR barred_at IS NOT NULL)
);
CREATE INDEX creci_checks_waiting_idx ON auth.creci_checks (asked_at, user_id) WHERE asked_at IS NOT NULL;
CREATE INDEX creci_checks_due_idx ON auth.creci_checks (check_again_on, user_id)
    WHERE decision = 'approved' AND asked_at IS NULL;
CREATE INDEX creci_checks_number_idx ON auth.creci_checks
    (creci_state, ltrim(upper(regexp_replace(creci_number, '[^[:alnum:]]', '', 'g')), '0'));

-- What happened to each check, and who of the team opened the card. card_opened is written before the photo is read, and
-- card_shown when it was ready to go: only the second proves a look. The API may only add to it.
CREATE TABLE auth.creci_check_events (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL REFERENCES auth.users (id),
    -- Empty when it was the person. Without a foreign key, as above.
    team_user_id UUID,
    event TEXT NOT NULL CHECK (event IN ('asked', 'card_opened', 'card_shown', 'approved', 'refused', 'suspended')),
    creci_number TEXT NOT NULL,
    creci_state TEXT NOT NULL,
    reason TEXT CHECK (reason IN (
        'card_unreadable', 'registration_differs', 'name_differs', 'not_found', 'not_active', 'reported', 'other'
    )),
    message TEXT CHECK (char_length(message) BETWEEN 10 AND 300),
    source TEXT CHECK (source IN ('council_search', 'council_certificate', 'council_contact')),
    -- The text that the person read when they asked for it.
    consent_version INT,
    session_id UUID NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    CHECK (team_user_id <> user_id),
    CHECK ((event = 'asked') = (team_user_id IS NULL)),
    CHECK ((event = 'asked') = (consent_version IS NOT NULL)),
    CHECK ((event IN ('refused', 'suspended')) = (reason IS NOT NULL)),
    CHECK ((reason IS NOT DISTINCT FROM 'other') = (message IS NOT NULL)),
    CHECK ((event = 'approved') = (source IS NOT NULL)),
    CHECK (NOT (event = 'suspended' AND reason = 'card_unreadable')),
    CHECK (NOT (event = 'refused' AND reason = 'reported'))
);
CREATE INDEX creci_check_events_user_idx ON auth.creci_check_events (user_id, occurred_at DESC, id DESC);
CREATE INDEX creci_check_events_team_idx ON auth.creci_check_events (team_user_id, occurred_at DESC, id DESC);
CREATE INDEX creci_check_events_number_idx ON auth.creci_check_events
    (creci_state, ltrim(upper(regexp_replace(creci_number, '[^[:alnum:]]', '', 'g')), '0'));

-- Who of the team opened which case, also without a decision. A search has one row for each person it found, and one
-- without a person when it found nobody. The API may only add to it.
CREATE TABLE auth.creci_case_views (
    id UUID PRIMARY KEY,
    user_id UUID REFERENCES auth.users (id),
    -- Without a foreign key, as above.
    team_user_id UUID NOT NULL,
    what TEXT NOT NULL CHECK (what IN ('case', 'photo', 'search')),
    session_id UUID NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    CHECK (user_id IS NOT NULL OR what = 'search')
);
CREATE INDEX creci_case_views_user_idx ON auth.creci_case_views (user_id);
CREATE INDEX creci_case_views_team_idx ON auth.creci_case_views (team_user_id, occurred_at);

ALTER TABLE auth.notices
    DROP CONSTRAINT notices_kind_check,
    ADD CONSTRAINT notices_kind_check CHECK (kind IN (
        'password_changed', 'email_changed', 'phone_changed',
        'two_factor_enabled', 'two_factor_disabled', 'second_step_blocked',
        'data_downloaded', 'left_agency', 'removed_from_agency', 'member_left', 'creci_check_ended'
    ));
