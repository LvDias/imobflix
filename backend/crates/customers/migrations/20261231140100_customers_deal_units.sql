SET LOCAL lock_timeout = '3s';

-- Of properties.units, without a foreign key between schemas. It leaves with the customer of the deal.
ALTER TABLE customers.deals ADD COLUMN unit_id UUID;
ALTER TABLE customers.deals ADD CONSTRAINT deals_unit_check CHECK (unit_id IS NULL OR floor_plan_id IS NOT NULL);

-- What the screen showed of a request to erase now also says the units and the reservations that lose the deal.
ALTER TABLE customers.confirmed_erasures DROP CONSTRAINT confirmed_erasures_kind_check;
ALTER TABLE customers.confirmed_erasures ADD CONSTRAINT confirmed_erasures_kind_check CHECK (kind IN ('property', 'authorization', 'rental_file', 'unit', 'unit_reservation'));
