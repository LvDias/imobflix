SET LOCAL lock_timeout = '3s';

ALTER TABLE finance.recurring_charges
    ADD COLUMN enters_on_due BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN enters_from DATE,
    ADD CONSTRAINT recurring_charges_entering_rule
        CHECK (NOT enters_on_due OR enters_from IS NOT NULL);
