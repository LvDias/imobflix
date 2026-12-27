-- The catalogue at the backup, the same on both sides: account 1 released an address to account 2. Runs after backup.sql.
INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at)
VALUES (id('a', 2), 'Conta de quem pede', 'cpf', '11144477735', now(), now());
INSERT INTO catalogue.participants VALUES (id('a', 1), '+5562900000001', 1, now(), id('m', 1), 1);
INSERT INTO catalogue.address_requests (id, action_id, offer_id, property_code, captor_workspace_id, asker_workspace_id,
    asked_by_member_id, asker_name, asker_creci, asker_whatsapp, reason, status, asked_at, expires_at, answered_at,
    answered_by_member_id, owner_agreed_version, released_until, reader_epoch, captor_epoch, asker_epoch, version)
VALUES (id('r', 1), id('r', 1), id('o', 1), 1, id('a', 1), id('a', 2), id('m', 9), 'Pessoa Inventada', 'GO-00000',
    '+5562900000003', 'visit', 'released', '2027-01-09T12:00Z', '2027-01-16T12:00Z', '2027-01-10T12:00Z', id('m', 1), 1,
    '2027-02-09', 0, 0, 0, 2);
INSERT INTO catalogue.address_openings VALUES (id('r', 1), '2027-01-10', id('m', 9));
INSERT INTO catalogue.readings VALUES (id('a', 2), id('o', 1), '2027-01-10', id('m', 9), now());
INSERT INTO catalogue.showings VALUES (id('a', 2), id('o', 1), '2027-01-10');
INSERT INTO catalogue.daily_totals VALUES (id('a', 2), '2027-01-10', 1, 1, 1);
