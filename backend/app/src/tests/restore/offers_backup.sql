-- The catalogue at the backup, the same on both sides: account 1 offers properties 1 to 3, and 2 only to accounts 2 and 3,
-- which asked for addresses. Runs after sites_backup.sql.
INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at)
VALUES (id('a', 2), 'Conta que escolhe', 'cpf', '11144477735', now(), now()),
       (id('a', 3), 'Conta escolhida', 'cpf', '52998224725', now(), now());
INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, partners_authorization_id,
    partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, offered_at, offered_by_member_id, version)
SELECT id('o', n), id('a', 1), id('i', n), CASE n WHEN 2 THEN 'chosen' ELSE 'everyone' END, id('iz', 2), 'signed/2',
       now(), id('m', 1), now(), id('m', 1), 1 FROM generate_series(1, 3) n;
INSERT INTO properties.catalogue_audiences SELECT id('o', 2), id('a', 1), id('a', n) FROM generate_series(2, 3) n;
INSERT INTO properties.catalogue_accesses VALUES (id('o', 2), id('a', 1), id('a', 2), 0, NULL), (id('o', 3), id('a', 1), id('a', 2), 0, NULL);
INSERT INTO properties.catalogue_offer_photos SELECT id('ok', n), id('a', 1), id('o', n), id('i', n), id('if', n) FROM generate_series(1, 2) n;
INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, asker_workspace_id,
    asked_by_member_id, asker_name, asker_creci, asker_whatsapp, reason, status, asked_at, expires_at,
    reader_epoch, captor_epoch, asker_epoch, version)
SELECT id('r', n), id('r', n), id('o', n), n, id('a', 1), id('a', 2), id('m', 9), 'Pessoa Inventada', 'GO-00000',
       '+5562900000003', 'visit', 'open', now(), now() + interval '7 days', 0, 0, 0, 1 FROM generate_series(2, 3) n;
