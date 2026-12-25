SET LOCAL lock_timeout = '3s';

-- The day a deal was marked as lost, in São Paulo. Empty in the ones lost before this: nobody guesses it.
ALTER TABLE customers.deals
    ADD COLUMN lost_on DATE,
    ADD CONSTRAINT deals_lost_on_with_reason CHECK (lost_on IS NULL OR loss_reason IS NOT NULL);
