-- After term_after.sql: which requests of the version in use count as asked to be erased.
-- 31 ended without an answer of its own, and what waited was erased.
-- 41 was answered with a yes that did not touch the copy of the agency. 42 has no answer yet, and the one of 32 was contested.
UPDATE customers.departure_requests SET answer = 'expired', answered_at = now(), customer_name = NULL, copy_erased_at = NULL WHERE id = id('r', 1);
UPDATE customers.departure_requests SET answer = 'done', contest_reason = NULL, copy_erased_at = NULL WHERE id = id('r', 4);
UPDATE customers.departure_requests SET copy_erased_at = NULL WHERE id = id('r', 5);
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, recorded_by_member_id, recorded_by_user_id,
    created_at, answer_until, told_at, answer, answered_at, contest_reason)
VALUES (id('r', 7), id('a', 1), id('x', 1), id('c', 32), 'erasure', id('m', 1), id('u', 1), now(), current_date + 3, now(), 'contested', now(), 'x');
-- What waited of 36 was erased before they arrived, and only the package says it. 37 is in the same deal.
DELETE FROM customers.broker_requests;
DELETE FROM customers.arrivals WHERE package_id = id('p', 36);
UPDATE customers.departure_packages SET arrived_at = NULL, erased_at = now() WHERE id = id('p', 36);
