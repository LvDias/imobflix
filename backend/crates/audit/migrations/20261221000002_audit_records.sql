CREATE SCHEMA IF NOT EXISTS audit;

CREATE TABLE audit.records (
    id UUID PRIMARY KEY,
    event_id UUID NOT NULL UNIQUE,
    workspace_id UUID NOT NULL,
    actor_id UUID NOT NULL,
    channel TEXT NOT NULL,
    action TEXT NOT NULL,
    entity TEXT NOT NULL,
    entity_id UUID NOT NULL,
    changes JSONB NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX records_workspace_occurred_idx ON audit.records (workspace_id, occurred_at DESC, id DESC);
CREATE INDEX records_workspace_entity_idx ON audit.records (workspace_id, entity, entity_id);
