CREATE TABLE assistant.model_calls (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    user_id UUID NOT NULL,
    answer_id UUID NOT NULL,
    model TEXT NOT NULL,
    business_day DATE NOT NULL,
    reserved_micros BIGINT NOT NULL CHECK (reserved_micros > 0),
    started_at TIMESTAMPTZ NOT NULL,
    charged_micros BIGINT CHECK (charged_micros >= 0),
    input_tokens BIGINT,
    cache_write_tokens BIGINT,
    cache_read_tokens BIGINT,
    output_tokens BIGINT,
    settled_at TIMESTAMPTZ,
    CHECK ((charged_micros IS NULL) = (settled_at IS NULL))
);

CREATE INDEX model_calls_of_day_idx ON assistant.model_calls (business_day);
