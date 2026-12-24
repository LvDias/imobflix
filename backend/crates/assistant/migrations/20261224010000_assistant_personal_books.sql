CREATE TABLE assistant.personal_book_choices (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    enabled BOOLEAN NOT NULL,
    chosen_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX personal_book_choices_latest_idx
    ON assistant.personal_book_choices (workspace_id, member_id, chosen_at DESC, id DESC);
