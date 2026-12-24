-- Apart from the ADD, so that reading every row does not hold the writes.
SET LOCAL lock_timeout = '3s';

ALTER TABLE customers.activities VALIDATE CONSTRAINT activities_kind_check;
