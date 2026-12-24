CREATE TABLE assistant.spend_warnings (
    month DATE PRIMARY KEY CHECK (extract(day FROM month) = 1),
    warned_at TIMESTAMPTZ NOT NULL
);
