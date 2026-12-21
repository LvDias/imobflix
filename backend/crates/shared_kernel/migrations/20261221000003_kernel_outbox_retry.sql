ALTER TABLE kernel.outbox
    ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    ADD COLUMN last_error TEXT,
    ADD COLUMN failed_at TIMESTAMPTZ;

DROP INDEX kernel.outbox_pending_idx;

CREATE INDEX outbox_pending_idx ON kernel.outbox (next_attempt_at, id)
    WHERE processed_at IS NULL AND failed_at IS NULL;
