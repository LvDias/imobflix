-- Apart from the ADD, so that reading every row does not hold the writes.
SET LOCAL lock_timeout = '3s';

ALTER TABLE auth.person_events VALIDATE CONSTRAINT person_events_event_check;
