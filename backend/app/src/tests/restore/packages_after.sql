-- 52 to 57 and 61 arrived after the backup. The agency still has 52; the others were erased there by the term.
SELECT a_package(n) FROM unnest(ARRAY[52, 53, 55, 56, 61]) n;
SELECT a_property(n + 100, 2, n) FROM unnest(ARRAY[52, 53, 54, 55, 56, 57, 61]) n;
SELECT an_arrival(n) FROM unnest(ARRAY[52, 53, 54, 55, 56, 57, 61]) n;
-- Every photo of these arrived. The ones of 53, 54, 56 and 57 still wait.
DELETE FROM properties.departure_package_files WHERE package_id IN (SELECT id('pk', n) FROM unnest(ARRAY[55, 61]) n);
UPDATE properties.departure_properties SET original_erased_at = now() WHERE property_id IN (SELECT id('i', n) FROM generate_series(53, 61) n WHERE n <> 60);
INSERT INTO properties.departure_properties (workspace_id, departure_id, property_id, left_at, original_erased_at)
VALUES (id('a', 1), id('x', 1), id('i', 56), now() - interval '20 days', now());
UPDATE properties.properties SET street = NULL, district = '', status = 'off_market', anonymized_at = now(), version = 2
 WHERE id IN (SELECT id('i', n) FROM unnest(ARRAY[53, 54, 55, 56, 57, 61]) n);
DELETE FROM properties.documents WHERE property_id IN (SELECT id('i', n) FROM unnest(ARRAY[53, 54, 55, 56, 57, 61]) n);
DELETE FROM properties.owners WHERE property_id IN (SELECT id('i', n) FROM unnest(ARRAY[53, 54, 55, 56, 57, 61]) n);
-- 58 and 59 were registered after the backup and left. Only 58 was copied.
SELECT a_property(n, 1, n) FROM generate_series(58, 59) n;
INSERT INTO properties.departure_properties (workspace_id, departure_id, property_id, left_at)
SELECT id('a', 1), id('x', 1), id('i', n), now() - interval '20 days' FROM generate_series(58, 59) n;
SELECT a_package(58);
-- The broker erased 53 there, and removed 57. The owner of 60 was erased while they waited, and the one of 61 asked for it.
UPDATE properties.properties SET deleted_at = now(), removed_by_member_id = id('m', 4) WHERE id = id('i', 157);
UPDATE properties.properties SET street = NULL, district = '', status = 'off_market', anonymized_at = now() WHERE id = id('i', 153);
INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, erased_at)
VALUES (id('p', 60), id('a', 1), id('x', 1), id('c', 60), now(), now());
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, recorded_by_member_id, recorded_by_user_id,
    created_at, answer_until, told_at, copy_erased_at, answer, answered_at)
VALUES (id('r', 61), id('a', 1), id('x', 1), id('c', 61), 'erasure', id('m', 1), id('u', 1), now(), current_date + 3, now(), now(), 'done', now());
-- What the operation decided to go on without.
INSERT INTO properties.departure_losses (id, workspace_id, departure_id, property_id, file_id, reason, decided_by, decided_at)
VALUES (id('l', 50), id('a', 1), id('x', 1), id('i', 50), id('id', 50), 'lost', 'new', now());
