-- The chat and the properties at the backup, the same on both sides. Runs after backup.sql. v = conversation, i = property.
INSERT INTO assistant.account_choices VALUES (id('ac', 1), id('a', 1), id('m', 1), true, 1, '2026-01-01T12:00Z');
INSERT INTO assistant.person_acceptances VALUES (id('pa', 1), id('a', 1), id('m', 1), 1, '2026-01-01T12:00Z');
INSERT INTO assistant.personal_book_choices VALUES (id('pb', 1), id('a', 1), id('m', 3), true, '2026-01-01T13:00Z');
INSERT INTO assistant.conversations
SELECT id('v', n), id('a', 1), id('m', 3), '2026-01-01T12:00Z', '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO assistant.messages (id, workspace_id, conversation_id, author, body, created_at)
SELECT id('g', n), id('a', 1), id('v', n), 'person', 'old', '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO assistant.conversation_records
SELECT id('a', 1), id('v', n), 'contact', id('c', 5), '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO assistant.model_calls (id, workspace_id, user_id, answer_id, model, business_day, reserved_micros, started_at)
VALUES (id('mc', 1), id('a', 1), id('u', 3), id('an', 1), 'm', '2026-01-01', 100, '2026-01-01T12:00Z');
INSERT INTO assistant.spend_warnings VALUES ('2025-12-01', '2025-12-30T12:00Z');
INSERT INTO customers.contract_templates
SELECT id('ct', n), id('a', 1), 'old', 'contract', 'old', 1, id('ca', n), '2026-01-01T12:00Z', '2026-01-01T12:00Z', NULL FROM generate_series(1, 2) n;
INSERT INTO dashboards.dashboards
SELECT id('db', n), id('a', 1), id('m', 3), 'old', '[]', 1, '2026-01-01T12:00Z', '2026-01-01T12:00Z' FROM generate_series(1, 2) n;

-- 1 is removed later, 2 emptied, 3 edited and 4 anonymized.
INSERT INTO properties.code_counters VALUES (id('a', 1), 4);
INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, category, status, title, title_is_manual,
    sale_price_cents, guarantees, state, city, district, street, reference_points, private_notes, version, created_at, updated_at)
SELECT id('i', n), id('a', 1), id('ia', n), n, id('m', 3), 'sale', 'house', 'available', 'old', true,
       100, '{}', 'GO', 'Cidade', 'Bairro', 'old', '{}', 'old', 1, now(), now() FROM generate_series(1, 4) n;
UPDATE properties.properties SET registry_number = 'old', registry_number_hash = 'old';
-- 3 is given to its broker later.
UPDATE properties.properties SET belongs_to = 'agency' WHERE id = id('i', 3);
INSERT INTO properties.side_requests (id, workspace_id, property_id, belongs_to, captor_member_id, requested_by_member_id, created_at)
VALUES (id('is', 1), id('a', 1), id('i', 3), 'captor', id('m', 3), id('m', 3), '2026-01-01T12:00Z');
INSERT INTO properties.owners SELECT id('a', 1), id('i', n), id('c', 5), id('m', 3), '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO properties.ad_texts (property_id, workspace_id, channel, body, source_hash, version)
SELECT id('i', n), id('a', 1), 'portal', 'old', repeat('0', 64), 1 FROM generate_series(1, 4) n;
INSERT INTO properties.price_changes
SELECT id('ip', n), id('a', 1), id('i', n), 'sale', NULL, 100, id('m', 3), '2026-01-01T12:00Z' FROM generate_series(1, 3) n;
-- Photo 1 is removed later, and 2 gets a caption.
INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, batch_place, position, status,
    content_type, sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at)
SELECT id('if', n), id('a', 1), id('i', 2), id('ig', n), id('ij', n), id('m', 3), id('ik', 1), n, n, 'preparing',
       'image/jpeg', sha256(n::text::bytea), 10, 0, '{}', '{}', 0, now(), now(), now() FROM generate_series(1, 2) n;
-- File 1 is removed later.
INSERT INTO properties.documents
SELECT id('id', n), id('a', 1), id('i', 2), 'other', 'old', 'property-documents/' || n, 'application/pdf', 10, id('m', 3), '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO properties.history
SELECT id('ih', n), id('a', 1), id('i', n), 'registered', NULL, NULL, '{}', id('m', 3), '2026-01-01T12:00Z' FROM generate_series(1, 3) n;
-- Both were given by customer 5. 1 is erased later, and 2 gets a file.
INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, starts_on, registered_by_member_id, version, created_at)
SELECT id('iz', n), id('a', 1), id('i', 2), id('iy', n), 'sale', 'old', false, '2026-01-01', id('m', 3), 1, '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO properties.authorization_signers SELECT id('a', 1), id('iz', n), id('c', 5) FROM generate_series(1, 2) n;
INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, starts_on, registered_by_member_id, version, created_at, file_name, storage_key, content_type, size_bytes, sent_at)
VALUES (id('iz', 5), id('a', 1), id('i', 4), id('iy', 5), 'sale', 'emptied', false, '2026-01-03', id('m', 3), 1, '2026-01-01T12:00Z', 'Pessoa.pdf', 'property-authorizations/5.pdf', 'application/pdf', 10, '2026-01-01T12:00Z');
INSERT INTO properties.authorization_signers VALUES (id('a', 1), id('iz', 5), id('c', 5));
-- Customer 7 is merged into 6 later: 6 was given by 7, and 7 by both.
INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, starts_on, registered_by_member_id, version, created_at)
SELECT id('iz', n), id('a', 1), id('i', 2), id('iy', n), 'sale', 'merged', false, '2026-01-04', id('m', 3), 1, '2026-01-01T12:00Z' FROM generate_series(6, 7) n;
INSERT INTO properties.authorization_signers VALUES (id('a', 1), id('iz', 6), id('c', 7)), (id('a', 1), id('iz', 7), id('c', 6)), (id('a', 1), id('iz', 7), id('c', 7));
INSERT INTO properties.authorization_events
SELECT id('ix', n), id('a', 1), id('iz', n), 'registered', '{}', id('m', 3), '2026-01-01T12:00Z' FROM generate_series(1, 2) n;

-- Development 1 has two floor plans, and 2 is removed later. List 2 waits, and is removed later.
INSERT INTO properties.developers (id, workspace_id, name, created_at) VALUES (id('dd', 1), id('a', 1), 'old', now());
INSERT INTO properties.developments (id, workspace_id, action_id, developer_id, registered_by_member_id, name, category, state, city, district, created_at, updated_at)
VALUES (id('dv', 1), id('a', 1), id('da', 1), id('dd', 1), id('m', 3), 'old', 'apartment', 'GO', 'Cidade', 'Bairro', now(), now());
INSERT INTO properties.floor_plans (id, workspace_id, development_id, action_id, added_by_member_id, name, category, availability, checked_on, created_at)
SELECT id('fp', n), id('a', 1), id('dv', 1), id('fa', n), id('m', 3), 'old ' || n, 'apartment', 'available', '2026-01-01', now() FROM generate_series(1, 2) n;
INSERT INTO properties.price_lists (id, workspace_id, development_id, action_id, starts_on, saved_by_member_id, created_at)
SELECT id('pl', n), id('a', 1), id('dv', 1), id('la', n), CASE n WHEN 1 THEN date '2026-01-01' ELSE '2999-01-01' END, id('m', 3), now() FROM generate_series(1, 2) n;
INSERT INTO properties.price_list_prices (workspace_id, development_id, price_list_id, floor_plan_id, price_cents)
SELECT id('a', 1), id('dv', 1), id('pl', n), id('fp', 1), 100 FROM generate_series(1, 2) n;
INSERT INTO properties.development_history (id, workspace_id, development_id, kind, changed_by_member_id, changed_at)
VALUES (id('dh', 1), id('a', 1), id('dv', 1), 'registered', id('m', 3), '2026-01-01T12:00Z');
-- File 1 of the development is removed later.
INSERT INTO properties.development_files
SELECT id('df', n), id('a', 1), id('dv', 1), 'book', 'old', 'development-files/' || n, 'application/pdf', 10, id('m', 3), '2026-01-01T12:00Z' FROM generate_series(1, 2) n;
-- Deal 2 has unit 1 and deal 3 has unit 2, both reserved.
INSERT INTO properties.units (id, workspace_id, development_id, floor_plan_id, action_id, added_by_member_id, number, checked_on, created_at)
SELECT id('un', n), id('a', 1), id('dv', 1), id('fp', 1), id('uo', n), id('m', 3), '10' || n, '2026-01-01', now() FROM generate_series(1, 2) n;
INSERT INTO properties.unit_reservations (id, workspace_id, unit_id, deal_id, action_id, reserved_by_member_id, created_at, ends_at)
SELECT id('ur', n), id('a', 1), id('un', n), id('d', n + 1), id('up', n), id('m', 3), now(), '2999-01-01T12:00Z' FROM generate_series(1, 2) n;
INSERT INTO properties.unit_history (id, workspace_id, unit_id, kind, changed_by_member_id, changed_at)
SELECT id('uh', n), id('a', 1), id('un', n), 'added', id('m', 3), now() FROM generate_series(1, 2) n;
UPDATE customers.deals d SET development_id = id('dv', 1), floor_plan_id = id('fp', 1), unit_id = id('un', n)
  FROM generate_series(1, 2) n WHERE d.id = id('d', n + 1);
-- Images 11 and 12 are of the development, 13 and 14 of floor plans 1 and 2. 11 and 14 are erased later.
INSERT INTO properties.photos (id, workspace_id, development_id, floor_plan_id, file_id, action_id, sent_by_member_id, batch_id, batch_place, position, status,
    content_type, sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at)
SELECT id('if', n), id('a', 1), CASE WHEN n < 13 THEN id('dv', 1) END, CASE WHEN n > 12 THEN id('fp', n - 12) END, id('ig', n), id('ij', n), id('m', 3), id('ik', 2), n - 10, n - 10, 'preparing',
       'image/jpeg', sha256(n::text::bytea), 10, 0, '{}', '{}', 0, now(), now(), now() FROM generate_series(11, 14) n;
-- The logo of account 1 is changed later. A version from before the logos also runs this file.
DO $$ BEGIN
    IF to_regclass('properties.photo_logos') IS NOT NULL THEN
        INSERT INTO properties.photo_logos VALUES (id('a', 1), 1, 'photo-logos/old.png', '2026-01-01T12:00Z');
    END IF;
END $$;
