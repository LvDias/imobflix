SET LOCAL lock_timeout = '3s';

ALTER TABLE auth.notices DROP CONSTRAINT notices_kind_check;
ALTER TABLE auth.notices ADD CONSTRAINT notices_kind_check CHECK (kind IN (
    'password_changed', 'email_changed', 'phone_changed',
    'two_factor_enabled', 'two_factor_disabled', 'second_step_blocked',
    'data_downloaded', 'left_agency', 'removed_from_agency', 'member_left', 'creci_check_ended',
    'account_export_requested'
)) NOT VALID;

-- Each request of the holder for the file of the whole account. The file is in the storage, by the id, only while
-- the row is 'building' or 'ready'.
CREATE TABLE auth.account_exports (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL REFERENCES auth.workspaces (id),
    user_id UUID NOT NULL REFERENCES auth.users (id),
    status TEXT NOT NULL CHECK (status IN ('waiting', 'building', 'ready', 'failed', 'too_large', 'removed')),
    attempts INTEGER NOT NULL DEFAULT 0,
    asked_at TIMESTAMPTZ NOT NULL,
    -- Of the last attempt: whoever was erased since then may be in the file.
    started_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ,
    left_out BIGINT,
    CONSTRAINT account_exports_building_started CHECK (status <> 'building' OR started_at IS NOT NULL),
    CONSTRAINT account_exports_ready_is_whole CHECK (
        status <> 'ready' OR num_nulls(started_at, expires_at, left_out) = 0
    )
);

CREATE UNIQUE INDEX account_exports_open_unique ON auth.account_exports (workspace_id)
    WHERE status IN ('waiting', 'building');
CREATE INDEX account_exports_workspace_idx ON auth.account_exports (workspace_id, asked_at DESC);
CREATE INDEX account_exports_live_idx ON auth.account_exports (asked_at)
    WHERE status IN ('waiting', 'building', 'ready');
