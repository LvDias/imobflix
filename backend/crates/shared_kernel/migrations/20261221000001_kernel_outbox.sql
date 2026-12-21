CREATE SCHEMA IF NOT EXISTS kernel;

CREATE TABLE kernel.outbox (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    event_type TEXT NOT NULL,
    payload JSONB NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL,
    processed_at TIMESTAMPTZ
);

CREATE INDEX outbox_pending_idx ON kernel.outbox (occurred_at, id) WHERE processed_at IS NULL;
