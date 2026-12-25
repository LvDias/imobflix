-- What a person arranged for themselves in one account. Only the arrangement: never a number, nor the result of a formula.
CREATE TABLE dashboards.dashboards (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 60),
    cards JSONB NOT NULL CHECK (jsonb_typeof(cards) = 'array'),
    version INTEGER NOT NULL CHECK (version >= 1),
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX dashboards_of_member_idx ON dashboards.dashboards (member_id, workspace_id, created_at, id);
