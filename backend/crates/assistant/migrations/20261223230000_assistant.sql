CREATE TABLE assistant.account_choices (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    enabled BOOLEAN NOT NULL,
    text_version SMALLINT NOT NULL CHECK (text_version > 0),
    chosen_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX account_choices_latest_idx
    ON assistant.account_choices (workspace_id, chosen_at DESC, id DESC);

CREATE TABLE assistant.person_acceptances (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    text_version SMALLINT NOT NULL CHECK (text_version > 0),
    accepted_at TIMESTAMPTZ NOT NULL,
    UNIQUE (workspace_id, member_id, text_version)
);
