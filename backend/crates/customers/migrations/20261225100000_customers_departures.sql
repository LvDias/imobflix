-- A membership with a row here has ended. Whoever comes back has a new membership.
CREATE TABLE customers.departures (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL UNIQUE,
    user_id UUID NOT NULL,
    ended_by_member_id UUID NOT NULL,
    left_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX departures_user_idx ON customers.departures (user_id, left_at);
