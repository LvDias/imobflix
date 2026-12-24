ALTER TABLE assistant.messages
    ADD COLUMN links JSONB NOT NULL DEFAULT '[]',
    ADD COLUMN has_outside_contact BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN is_interrupted BOOLEAN NOT NULL DEFAULT false;
