ALTER TABLE customers.deals
    ADD COLUMN fee_cents BIGINT CHECK (fee_cents >= 0),
    ADD COLUMN fee_percentage NUMERIC(7, 4) CHECK (fee_percentage BETWEEN 0 AND 100),
    ADD COLUMN contract_url TEXT CHECK (contract_url LIKE 'https://%'),
    ADD COLUMN closing_id UUID,
    ADD COLUMN closed_on DATE,
    ADD COLUMN loss_reason TEXT CHECK (loss_reason IN ('price', 'credit_denied', 'bought_elsewhere', 'gave_up', 'no_answer', 'other')),
    ADD CONSTRAINT deals_one_typed_fee CHECK (num_nonnulls(fee_cents, fee_percentage) <= 1),
    ADD CONSTRAINT deals_closing_with_date CHECK ((closing_id IS NULL) = (closed_on IS NULL)),
    ADD CONSTRAINT deals_one_ending CHECK (num_nonnulls(closing_id, loss_reason) <= 1);

CREATE UNIQUE INDEX deals_closing_unique ON customers.deals (closing_id);
