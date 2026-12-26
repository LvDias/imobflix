-- What a term of the contract was before each change that counts only from a month on. The changes are undone in
-- the months before `from_month`, the last one first. Without a row, the contract holds in every month. An amount and
-- who pays it have rows of their own, because each one may count from another month.
CREATE TABLE properties.rental_earlier_amounts (
    workspace_id UUID NOT NULL,
    rental_id UUID NOT NULL,
    -- The order of the changes of the rental.
    position INT NOT NULL CHECK (position >= 0),
    item TEXT NOT NULL CHECK (item IN ('rent', 'condominium_fee', 'condominium_fee_payer', 'property_tax',
        'property_tax_payer', 'fee', 'fee_base')),
    from_month DATE NOT NULL CHECK (EXTRACT(DAY FROM from_month) = 1),
    -- Empty when the contract did not have it, and in a fee in %.
    amount_cents BIGINT CHECK (amount_cents BETWEEN 0 AND 99999999999),
    -- Empty when nobody had chosen.
    payer TEXT CHECK (payer IN ('tenant', 'with_rent')),
    fee_percentage NUMERIC(5, 2) CHECK (fee_percentage BETWEEN 0 AND 100),
    fee_base TEXT CHECK (fee_base IN ('rent', 'rent_and_charges')),
    -- Who changed it. Empty only in what came with the property from another account.
    member_id UUID,
    has_arrived BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL,
    CONSTRAINT rental_earlier_amounts_member_check CHECK (member_id IS NOT NULL OR has_arrived),
    PRIMARY KEY (workspace_id, rental_id, position),
    CHECK (item <> 'rent' OR amount_cents IS NOT NULL),
    CHECK (amount_cents IS NULL OR item IN ('rent', 'condominium_fee', 'property_tax', 'fee')),
    CHECK (payer IS NULL OR item IN ('condominium_fee_payer', 'property_tax_payer')),
    CHECK (fee_percentage IS NULL OR (item = 'fee' AND amount_cents IS NULL)),
    CHECK ((fee_base IS NOT NULL) = (item = 'fee_base')),
    FOREIGN KEY (workspace_id, rental_id) REFERENCES properties.rentals (workspace_id, id) ON DELETE CASCADE
);
