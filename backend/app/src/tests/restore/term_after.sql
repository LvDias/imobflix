-- All of them arrived, and then the agency erased its copy by the term.
INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at)
SELECT id('a', 1), id('x', 1), id('c', n), now() - interval '20 days' FROM unnest(ARRAY[33, 43]) n;
INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at)
SELECT id('p', n), id('a', 1), id('x', 1), id('c', n), '\x01', now() FROM unnest(ARRAY[32, 33, 38, 42]) n;
UPDATE customers.departure_packages SET content = NULL, arrived_at = now();
DELETE FROM customers.departure_package_files;
DELETE FROM customers.departure_package_fields;
DELETE FROM customers.departure_package_deals;
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, first_contact_on, legal_basis, version, created_at, updated_at)
SELECT id('c', n + 20), id('a', 2), 'person', 'Cliente', '', '{}', current_date, 'pre_contract', 1, now(), now() FROM generate_series(31, 42) n;
INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, changes, missing_files, files_may_name_others)
SELECT id('a', 2), id('c', n + 20), id('p', n), now(), '{}', '{}', false FROM generate_series(31, 42) n;
UPDATE customers.contacts SET name = 'Pessoa removida', whatsapp = '', rg = NULL, anonymized_at = now(), deleted_at = now(), version = 2
 WHERE id IN (SELECT id('c', n) FROM generate_series(31, 42) n);
UPDATE customers.deals SET description = NULL, version = 2 WHERE id IN (SELECT id('d', n) FROM generate_series(31, 42) n);
UPDATE customers.activities SET body = NULL, version = 2 WHERE id IN (SELECT id('v', n) FROM generate_series(31, 42) n);
DELETE FROM customers.departure_fields;
DELETE FROM customers.departure_files;
UPDATE customers.departure_contacts SET original_erased_at = now(), document_hash = CASE WHEN contact_id IN (id('c', 32), id('c', 34)) THEN '\x09'::bytea END;
UPDATE customers.contact_documents SET file_name = '', deleted_at = now() WHERE id IN (SELECT id('b', n) FROM generate_series(31, 42) n);
-- In the individual account 34 was erased and 35 was removed. The broker passed on that 36 asked to be erased.
UPDATE customers.contacts SET anonymized_at = now(), deleted_at = now() WHERE id = id('c', 54);
UPDATE customers.contacts SET deleted_at = now() WHERE id = id('c', 55);
INSERT INTO customers.broker_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, created_at, told_on, answer, answered_at)
VALUES (id('br', 1), id('a', 1), id('x', 1), id('c', 36), 'erasure', NULL, now(), current_date, 'refused', now()),
-- And asked again, which nobody answered yet: 36 is still in a property of the agency.
       (id('br', 2), id('a', 1), id('x', 1), id('c', 36), 'erasure', '\x06', now(), current_date, NULL, NULL);
-- 31 asked after the term, and nobody answered yet. The package of 38 was erased because they asked while they waited.
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, recorded_by_member_id,
    recorded_by_user_id, created_at, answer_until, told_at)
VALUES (id('r', 1), id('a', 1), id('x', 1), id('c', 31), 'erasure', '\x05', id('m', 1), id('u', 1), now(), current_date - 3, now()),
       (id('r', 2), id('a', 1), id('x', 1), id('c', 38), 'erasure', NULL, id('m', 1), id('u', 1), now(), current_date - 3, now());
UPDATE customers.departure_requests SET answer = 'done', answered_at = now() WHERE id = id('r', 2);
UPDATE customers.departure_requests SET copy_erased_at = now();
-- 43 asked after the term too, and the broker contested. The agency erased 44 by itself.
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, recorded_by_member_id,
    recorded_by_user_id, created_at, answer_until, told_at, copy_erased_at, answer, answered_at, contest_reason)
VALUES (id('r', 3), id('a', 1), id('x', 1), id('c', 43), 'erasure', NULL, id('m', 1), id('u', 1), now(), current_date + 3, now(), now(),
        'contested', now(), 'x');
UPDATE customers.contacts SET name = 'Pessoa removida', whatsapp = '', anonymized_at = now(), deleted_at = now(), version = 2
 WHERE id IN (id('c', 43), id('c', 44));
-- 41 and 42 asked after the term: the broker contested the one of 41, and nobody answered the one of 42, whose backup has no package.
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, recorded_by_member_id,
    recorded_by_user_id, created_at, answer_until, told_at, copy_erased_at, answer, answered_at, contest_reason)
VALUES (id('r', 4), id('a', 1), id('x', 1), id('c', 41), 'erasure', NULL, id('m', 1), id('u', 1), now(), current_date + 3, now(), now(), 'contested', now(), 'x'),
       (id('r', 5), id('a', 1), id('x', 1), id('c', 42), 'erasure', '\x05', id('m', 1), id('u', 1), now(), current_date - 3, now(), now(), NULL, NULL, NULL);
-- 35 asked too, and the broker answered: the backup has the copy already erased by the term, and not the request.
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, recorded_by_member_id, recorded_by_user_id,
    created_at, answer_until, told_at, copy_erased_at, answer, answered_at)
VALUES (id('r', 6), id('a', 1), id('x', 1), id('c', 35), 'erasure', id('m', 1), id('u', 1), now(), current_date + 3, now(), now(), 'done', now());
