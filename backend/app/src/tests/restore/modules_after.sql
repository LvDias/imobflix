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

UPDATE properties.properties SET title = 'new', street = 'new', private_notes = 'new', sale_price_cents = 200, version = 3,
       deleted_at = now(), removed_by_member_id = id('m', 1) WHERE id = id('i', 1);
DELETE FROM properties.owners WHERE property_id = id('i', 2);
-- The second customer was created after the backup, which is lost.
INSERT INTO properties.owners SELECT id('a', 1), id('i', 3), contact_id, id('m', 3), '2026-01-02T12:00Z' FROM unnest(ARRAY[id('c', 5), id('c', 99)]) contact_id;
UPDATE properties.properties SET title = 'Casa, Cidade', title_is_manual = false, status = 'off_market', district = '', street = NULL, private_notes = NULL,
       registry_number = NULL, registry_number_hash = NULL, anonymized_at = now(), version = 2 WHERE id = id('i', 4);
UPDATE properties.properties SET street = NULL, private_notes = NULL, registry_number = NULL, registry_number_hash = NULL, version = 2 WHERE id = id('i', 2);
UPDATE properties.properties SET title = 'new', street = 'new', private_notes = 'new', sale_price_cents = 200, version = 2 WHERE id = id('i', 3);
INSERT INTO properties.price_changes
SELECT id('ip', n + 3), id('a', 1), id('i', n), 'sale', 100, 200, id('m', 3), '2026-01-02T12:00Z' FROM unnest(ARRAY[1, 3]) n;
INSERT INTO properties.history
VALUES (id('ih', 4), id('a', 1), id('i', 1), 'removed', NULL, NULL, '{}', id('m', 1), '2026-01-02T12:00Z'),
       (id('ih', 5), id('a', 1), id('i', 3), 'updated', NULL, NULL, '{prices}', id('m', 3), '2026-01-02T12:00Z');
-- Code 5 was given after the backup.
UPDATE properties.code_counters SET last_number = 5;
