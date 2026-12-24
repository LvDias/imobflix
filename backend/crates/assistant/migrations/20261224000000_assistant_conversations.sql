CREATE TABLE assistant.conversations (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    last_message_at TIMESTAMPTZ NOT NULL,
    UNIQUE (workspace_id, id)
);

CREATE INDEX conversations_of_member_idx
    ON assistant.conversations (workspace_id, member_id, last_message_at DESC, id DESC);

CREATE TABLE assistant.messages (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    conversation_id UUID NOT NULL,
    author TEXT NOT NULL CHECK (author IN ('person', 'assistant')),
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    FOREIGN KEY (workspace_id, conversation_id)
        REFERENCES assistant.conversations (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX messages_of_conversation_idx
    ON assistant.messages (workspace_id, conversation_id, created_at, id);

CREATE TABLE assistant.conversation_records (
    workspace_id UUID NOT NULL,
    conversation_id UUID NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('contact', 'deal', 'book')),
    record_id UUID NOT NULL,
    read_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (workspace_id, conversation_id, kind, record_id),
    FOREIGN KEY (workspace_id, conversation_id)
        REFERENCES assistant.conversations (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX conversation_records_of_record_idx
    ON assistant.conversation_records (workspace_id, kind, record_id);
