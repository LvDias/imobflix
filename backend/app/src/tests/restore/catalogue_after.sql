-- After the backup: the captor ended the release, account 2 was suspended and blocked, the old lines to count left, and
-- account 3, which is lost, asked for an address and was asked for one. Runs only in the current database.
UPDATE catalogue.address_requests SET status = 'ended', asker_whatsapp = NULL, ended_at = now(), end_cause = 'captor', version = 3;
INSERT INTO catalogue.address_openings VALUES (id('r', 1), '2027-01-11', id('m', 9));
UPDATE auth.workspaces SET access_epoch = 3 WHERE id = id('a', 2);
INSERT INTO catalogue.blocks VALUES (id('a', 2), now());
UPDATE catalogue.participants SET partner_whatsapp = '+5562900000002', version = 2;
UPDATE catalogue.readings SET read_on = '2027-01-11';
UPDATE catalogue.showings SET shown_on = '2027-01-11';
UPDATE catalogue.daily_totals SET pages = 9;
INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at)
VALUES (id('a', 3), 'Conta perdida', 'cpf', '52998224725', now(), now());
INSERT INTO catalogue.participants VALUES (id('a', 3), '+5562900000004', 1, now(), id('m', 7), 1);
INSERT INTO catalogue.blocks VALUES (id('a', 3), now());
INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, asker_workspace_id,
    asked_by_member_id, asker_name, asker_creci, reason, status, asked_at, expires_at, answered_at, answered_by_member_id,
    reader_epoch, captor_epoch, asker_epoch, version)
VALUES (id('r', 2), id('r', 2), id('o', 1), 2, id('a', 1), id('a', 3), id('m', 7), 'Pessoa Inventada', 'GO-11111',
        'customer', 'refused', now(), now() + interval '7 days', now(), id('m', 1), 0, 0, 0, 2),
       (id('r', 3), id('r', 3), id('o', 3), 3, id('a', 3), id('a', 2), id('m', 9), 'Pessoa Inventada', 'GO-00000',
        'customer', 'refused', now(), now() + interval '7 days', now(), id('m', 7), 0, 0, 0, 2);
