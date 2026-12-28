-- What people did in the chat and in the properties after the backup. Runs only in the current database.
INSERT INTO assistant.account_choices VALUES (id('ac', 2), id('a', 1), id('m', 1), false, 1, '2026-01-02T12:00Z');
INSERT INTO assistant.person_acceptances VALUES (id('pa', 3), id('a', 1), id('m', 3), 1, '2026-01-02T12:00Z');
INSERT INTO assistant.personal_book_choices VALUES (id('pb', 2), id('a', 1), id('m', 3), false, '2026-01-02T11:00Z');
DELETE FROM assistant.conversations WHERE id = id('v', 1);
-- 4 is of a membership created after the backup, which is lost.
INSERT INTO assistant.conversations
SELECT id('v', n), id('a', 1), CASE n WHEN 3 THEN id('m', 3) ELSE id('m', 9) END, '2026-01-02T12:00Z', '2026-01-02T12:00Z' FROM generate_series(3, 4) n;
INSERT INTO assistant.messages (id, workspace_id, conversation_id, author, body, created_at, links, answer_to)
SELECT id('g', n), id('a', 1), id('v', n), 'assistant', 'new', '2026-01-02T12:00Z', '[{"kind": "contact"}]', id('g', 2) FROM generate_series(3, 4) n;
INSERT INTO assistant.conversation_records
SELECT id('a', 1), id('v', n), 'contact', id('c', 5), '2026-01-02T12:00Z' FROM generate_series(3, 4) n;
UPDATE assistant.model_calls SET charged_micros = 60, input_tokens = 1, output_tokens = 1, settled_at = '2026-01-01T12:01Z';
-- 2 is of an account created after the backup, and 3 no longer has the login.
INSERT INTO assistant.model_calls (id, workspace_id, user_id, answer_id, model, business_day, reserved_micros, started_at)
VALUES (id('mc', 2), id('a', 9), id('u', 9), id('an', 2), 'm', '2026-01-02', 100, '2026-01-02T12:00Z'),
       (id('mc', 3), id('a', 1), NULL, id('an', 3), 'm', '2026-01-02', 100, '2026-01-02T12:00Z');
INSERT INTO assistant.spend_warnings VALUES ('2026-01-01', '2026-01-02T12:00Z');
-- 1 was removed, 2 changed, and 4 is of an account created after the backup.
UPDATE customers.contract_templates SET name = '', text = '', deleted_at = '2026-01-02T12:00Z' WHERE id = id('ct', 1);
UPDATE customers.contract_templates SET text = 'new', version = 2 WHERE id = id('ct', 2);
INSERT INTO customers.contract_templates
SELECT id('ct', n), CASE n WHEN 3 THEN id('a', 1) ELSE id('a', 9) END, 'new', 'contract', 'new', 1, id('ca', n), '2026-01-02T12:00Z', '2026-01-02T12:00Z', NULL FROM generate_series(3, 4) n;
-- 1 was erased, 2 changed, and 4 is of a membership created after the backup, which is lost.
DELETE FROM dashboards.dashboards WHERE id = id('db', 1);
UPDATE dashboards.dashboards SET name = 'new', version = 2 WHERE id = id('db', 2);
INSERT INTO dashboards.dashboards
SELECT id('db', n), id('a', 1), CASE n WHEN 3 THEN id('m', 3) ELSE id('m', 9) END, 'new', '[]', 1, '2026-01-02T12:00Z', '2026-01-02T12:00Z' FROM generate_series(3, 4) n;

UPDATE properties.properties SET title = 'new', street = 'new', private_notes = 'new', sale_price_cents = 200, version = 3,
       deleted_at = now(), removed_by_member_id = id('m', 1) WHERE id = id('i', 1);
DELETE FROM properties.owners WHERE property_id = id('i', 2);
-- The second customer was created after the backup, which is lost.
INSERT INTO properties.owners SELECT id('a', 1), id('i', 3), contact_id, id('m', 3), '2026-01-02T12:00Z' FROM unnest(ARRAY[id('c', 5), id('c', 99)]) contact_id;
UPDATE properties.properties SET title = 'Casa, Cidade', title_is_manual = false, status = 'off_market', district = '', street = NULL, private_notes = NULL,
       registry_number = NULL, registry_number_hash = NULL, anonymized_at = now(), version = 2 WHERE id = id('i', 4);
DELETE FROM properties.ad_texts WHERE property_id = id('i', 4);
UPDATE properties.ad_texts SET body = 'new', version = 2 WHERE property_id = id('i', 3);
UPDATE properties.ad_texts SET body = NULL WHERE property_id = id('i', 2);
UPDATE properties.properties SET street = NULL, private_notes = NULL, registry_number = NULL, registry_number_hash = NULL, version = 2 WHERE id = id('i', 2);
UPDATE properties.properties SET title = 'new', street = 'new', private_notes = 'new', sale_price_cents = 200, version = 2 WHERE id = id('i', 3);
INSERT INTO properties.price_changes
SELECT id('ip', n + 3), id('a', 1), id('i', n), 'sale', 100, 200, id('m', 3), '2026-01-02T12:00Z' FROM unnest(ARRAY[1, 3]) n;
INSERT INTO properties.history
VALUES (id('ih', 4), id('a', 1), id('i', 1), 'removed', NULL, NULL, '{}', id('m', 1), '2026-01-02T12:00Z'),
       (id('ih', 5), id('a', 1), id('i', 3), 'updated', NULL, NULL, '{prices}', id('m', 3), '2026-01-02T12:00Z');
-- Code 5 was given after the backup.
UPDATE properties.code_counters SET last_number = 5;
-- Photo 1 was removed and its files erased, and 3 was sent. 4 is of a property registered after the backup, which is lost.
DELETE FROM properties.photos WHERE id = id('if', 1);
UPDATE properties.photos SET caption = 'new', position = 1 WHERE id = id('if', 2);
UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = id('m', 3) WHERE id = id('i', 3);
-- And then leaves with them.
UPDATE properties.properties SET leaving_since = '2026-01-02T12:00Z', transferred_at = '2026-01-03T12:00Z' WHERE id = id('i', 3);
INSERT INTO properties.departure_properties VALUES (id('a', 1), id('dp', 1), id('i', 3), '2026-01-03T12:00Z');
UPDATE properties.side_requests SET status = 'accepted', answered_at = '2026-01-02T12:00Z', answered_by_member_id = id('m', 1);
INSERT INTO properties.side_requests (id, workspace_id, property_id, belongs_to, captor_member_id, requested_by_member_id, created_at)
VALUES (id('is', 2), id('a', 1), id('i', 3), 'agency', id('m', 3), id('m', 1), '2026-01-03T12:00Z');
UPDATE properties.properties SET photos_version = 4 WHERE id = id('i', 2);
INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, category, status, title, title_is_manual,
    guarantees, state, city, district, reference_points, version, created_at, updated_at)
VALUES (id('i', 5), id('a', 1), id('ia', 5), 5, id('m', 3), 'sale', 'house', 'available', 'new', true,
        '{}', 'GO', 'Cidade', 'Bairro', '{}', 1, now(), now());
INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, batch_place, position, status,
    content_type, sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at)
SELECT id('if', n), id('a', 1), id('i', CASE n WHEN 3 THEN 2 ELSE 5 END), id('ig', n), id('ij', n), id('m', 3), id('ik', 1), n, 2, 'preparing',
       'image/jpeg', sha256(n::text::bytea), 10, 0, '{}', '{}', 0, now(), now(), now() FROM generate_series(3, 4) n;
-- The same with the files: 1 was removed, 3 was sent, and 4 is of the property that is lost.
DELETE FROM properties.documents WHERE id = id('id', 1);
INSERT INTO properties.documents
SELECT id('id', n), id('a', 1), id('i', CASE n WHEN 3 THEN 2 ELSE 5 END), 'other', 'new', 'property-documents/' || n, 'application/pdf', 10, id('m', 3), '2026-01-02T12:00Z' FROM generate_series(3, 4) n;
-- 1 was erased, 2 got its file, 3 is of a customer who is lost, and 4 of the property that is lost.
DELETE FROM properties.authorization_events WHERE authorization_id = id('iz', 1);
DELETE FROM properties.authorization_signers WHERE authorization_id = id('iz', 1);
DELETE FROM properties.authorizations WHERE id = id('iz', 1);
-- Customer 7 was merged into 6.
UPDATE customers.contacts SET deleted_at = now(), merged_into_id = id('c', 6), version = 2 WHERE id = id('c', 7);
DELETE FROM properties.authorization_signers WHERE contact_id = id('c', 7);
INSERT INTO properties.authorization_signers VALUES (id('a', 1), id('iz', 6), id('c', 6));
UPDATE properties.authorizations SET file_name = 'Autorização assinada.pdf', version = 2 WHERE id = id('iz', 5);
UPDATE properties.authorizations SET given_to = 'new', version = 2, file_name = 'new', storage_key = 'property-authorizations/2',
       content_type = 'application/pdf', size_bytes = 10, sent_at = '2026-01-02T12:00Z' WHERE id = id('iz', 2);
INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, starts_on, registered_by_member_id, version, created_at)
SELECT id('iz', n), id('a', 1), id('i', CASE n WHEN 3 THEN 3 ELSE 5 END), id('iy', n), 'sale', 'new', false, '2026-01-02', id('m', 3), 1, '2026-01-02T12:00Z' FROM generate_series(3, 4) n;
INSERT INTO properties.authorization_signers VALUES (id('a', 1), id('iz', 3), id('c', 99)), (id('a', 1), id('iz', 4), id('c', 5));
INSERT INTO properties.authorization_events
SELECT id('ix', n), id('a', 1), id('iz', CASE n WHEN 5 THEN 2 ELSE n END), CASE n WHEN 5 THEN 'file_sent' ELSE 'registered' END, '{}', id('m', 3), '2026-01-02T12:00Z' FROM generate_series(3, 5) n;

-- The development gets another price list, loses the one that waited and floor plan 2, and its developer another name.
UPDATE properties.developers SET name = 'new', version = 2;
UPDATE properties.developments SET name = 'new', version = 2, photos_version = 3;
DELETE FROM properties.photos WHERE id IN (id('if', 11), id('if', 14));
UPDATE properties.floor_plans SET deleted_at = now(), version = 2 WHERE id = id('fp', 2);
DELETE FROM properties.price_lists WHERE id = id('pl', 2);
UPDATE properties.price_list_prices SET price_cents = 150;
INSERT INTO properties.price_list_changes (id, workspace_id, development_id, price_list_id, floor_plan_id, from_price_cents, to_price_cents, changed_by_member_id, changed_at)
VALUES (id('pc', 1), id('a', 1), id('dv', 1), id('pl', 1), id('fp', 1), 100, 150, id('m', 3), now());
INSERT INTO properties.price_lists (id, workspace_id, development_id, action_id, starts_on, saved_by_member_id, created_at)
VALUES (id('pl', 3), id('a', 1), id('dv', 1), id('la', 3), '2026-02-01', id('m', 3), now());
INSERT INTO properties.price_list_prices (workspace_id, development_id, price_list_id, floor_plan_id, price_cents)
VALUES (id('a', 1), id('dv', 1), id('pl', 3), id('fp', 1), 200);
-- File 1 of the development was removed and 3 was sent.
DELETE FROM properties.development_files WHERE id = id('df', 1);
INSERT INTO properties.development_files
VALUES (id('df', 3), id('a', 1), id('dv', 1), 'price_list', 'new', 'development-files/3', 'application/pdf', 10, id('m', 3), '2026-01-02T12:00Z');
-- The customer of deal 2 is anonymized, unit 2 is sold and then removed, and unit 3 is reserved for a deal that the backup does not have.
UPDATE properties.unit_reservations SET deal_id = NULL WHERE id = id('ur', 1);
UPDATE customers.deals SET unit_id = NULL WHERE id = id('d', 2);
UPDATE properties.unit_reservations SET closed_at = now(), closed_as = 'sold' WHERE id = id('ur', 2);
UPDATE properties.units SET sold_at = now(), deleted_at = now(), removed_by_member_id = id('m', 3), version = 3 WHERE id = id('un', 2);
INSERT INTO customers.deals (id, workspace_id, stage_id, position, development_id, floor_plan_id, unit_id, version, created_at, updated_at)
VALUES (id('d', 20), id('a', 1), id('g', 1), 20, id('dv', 1), id('fp', 1), id('un', 3), 1, now(), now());
INSERT INTO properties.units (id, workspace_id, development_id, floor_plan_id, action_id, added_by_member_id, number, checked_on, created_at)
VALUES (id('un', 3), id('a', 1), id('dv', 1), id('fp', 1), id('uo', 3), id('m', 3), '103', '2026-01-01', now());
INSERT INTO properties.unit_reservations (id, workspace_id, unit_id, deal_id, action_id, reserved_by_member_id, created_at, ends_at)
VALUES (id('ur', 3), id('a', 1), id('un', 3), id('d', 20), id('up', 3), id('m', 3), now(), '2999-01-01T12:00Z');
-- 2 was registered after the backup, and stays. 3 is of an account that is lost.
INSERT INTO properties.developers (id, workspace_id, name, created_at) VALUES (id('dd', 3), id('a', 99), 'lost', now());
INSERT INTO properties.developments (id, workspace_id, action_id, developer_id, registered_by_member_id, name, category, state, city, district, created_at, updated_at)
SELECT id('dv', n), id('a', CASE n WHEN 2 THEN 1 ELSE 99 END), id('da', n), id('dd', CASE n WHEN 2 THEN 1 ELSE 3 END), id('m', 3), 'after', 'apartment', 'GO', 'Cidade', 'Bairro', now(), now() FROM generate_series(2, 3) n;
INSERT INTO properties.photos (id, workspace_id, development_id, floor_plan_id, file_id, action_id, sent_by_member_id, batch_id, batch_place, position, status,
    content_type, sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at)
SELECT id('if', n), id('a', CASE n WHEN 15 THEN 1 ELSE 99 END), id('dv', n - 13), NULL, id('ig', n), id('ij', n), id('m', 3), id('ik', 2), n - 10, 1, 'preparing',
       'image/jpeg', sha256(n::text::bytea), 10, 0, '{}', '{}', 0, now(), now(), now() FROM generate_series(15, 16) n;
-- The second is about a property registered after the backup, which is lost.
INSERT INTO customers.owner_notices (id, workspace_id, member_id, property_id, kind, actor_member_id, fields, occurred_at)
SELECT id('n', n), id('a', 1), id('m', 3), id('i', n), 'property_edited', id('m', 1), '{photos}', '2026-01-02T12:00Z' FROM unnest(ARRAY[3, 99]) n;
-- Its file from before was erased, and photo 2 already shows the new one.
UPDATE properties.photo_logos SET version = 2, storage_key = 'photo-logos/new.png';
UPDATE properties.photos SET status = 'ready', version_widths = '{320}', version_heights = '{200}', versions_bytes = 5,
    logo_version = 2, logo_started = 2, logo_ended = 2 WHERE id = id('if', 2);
