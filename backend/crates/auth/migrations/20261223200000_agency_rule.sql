ALTER TABLE auth.workspaces
    ADD COLUMN hold_days SMALLINT CHECK (hold_days BETWEEN 1 AND 180),
    ADD CONSTRAINT workspaces_hold_days_only_in_agencies CHECK (hold_days IS NULL OR kind = 'agency');

CREATE UNIQUE INDEX members_user_workspace_key ON auth.members (user_id, workspace_id)
    WHERE deleted_at IS NULL;

CREATE TABLE auth.rule_acceptances (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL REFERENCES auth.workspaces (id),
    member_id UUID NOT NULL REFERENCES auth.members (id),
    workspace_name TEXT NOT NULL,
    text_version SMALLINT NOT NULL CHECK (text_version > 0),
    hold_days SMALLINT NOT NULL CHECK (hold_days BETWEEN 1 AND 180),
    accepted_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX rule_acceptances_member_idx
    ON auth.rule_acceptances (member_id, accepted_at DESC, id DESC);
