CREATE SCHEMA IF NOT EXISTS billing;

CREATE TABLE billing.plans (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    monthly_price_cents BIGINT NOT NULL CHECK (monthly_price_cents >= 0),
    published_properties_limit BIGINT CHECK (published_properties_limit >= 0),
    published_properties_unit_price_cents BIGINT NOT NULL CHECK (published_properties_unit_price_cents >= 0),
    received_leads_limit BIGINT CHECK (received_leads_limit >= 0),
    received_leads_unit_price_cents BIGINT NOT NULL CHECK (received_leads_unit_price_cents >= 0)
);

INSERT INTO billing.plans (
    id, name, monthly_price_cents,
    published_properties_limit, published_properties_unit_price_cents,
    received_leads_limit, received_leads_unit_price_cents
) VALUES ('019b4000-0000-7000-8000-000000000010', 'Gratuito', 0, NULL, 0, NULL, 0);

CREATE TABLE billing.subscriptions (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL UNIQUE,
    plan_id UUID NOT NULL REFERENCES billing.plans (id),
    status TEXT NOT NULL CHECK (status IN ('active')),
    started_at TIMESTAMPTZ NOT NULL
);

CREATE TABLE billing.usage_records (
    id UUID PRIMARY KEY,
    event_id UUID NOT NULL UNIQUE,
    workspace_id UUID NOT NULL,
    metric TEXT NOT NULL CHECK (metric IN ('published_properties', 'received_leads')),
    period_start DATE NOT NULL,
    occurred_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX usage_records_workspace_period_idx ON billing.usage_records (workspace_id, period_start);
