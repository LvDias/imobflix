-- After the backup, with the offer of 1 already closed: our team held the offer of 2, account 2 left who sees it and account 4,
-- which is lost, entered. The address of 3 was released. Runs only in the current database, after sites_after.sql.
UPDATE properties.catalogue_offers SET held_at = now(), version = 2 WHERE id = id('o', 2);
DELETE FROM properties.catalogue_audiences WHERE reader_workspace_id = id('a', 2);
UPDATE properties.catalogue_accesses SET epoch = 1, epoch_cause = 'audience' WHERE offer_id = id('o', 2);
UPDATE catalogue.address_requests SET status = 'released', answered_at = now(), answered_by_member_id = id('m', 1),
       owner_agreed_version = 1, released_until = (now() AT TIME ZONE 'America/Sao_Paulo')::date + 30, version = 2 WHERE id = id('r', 3);
INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at)
VALUES (id('a', 4), 'Conta perdida', 'cpf', '39053344705', now(), now());
INSERT INTO properties.catalogue_audiences VALUES (id('o', 2), id('a', 1), id('a', 4));
-- 1 was offered again, held and removed. Its copy still says that it is on the site, to show that it does not come back so.
INSERT INTO properties.site_listings (property_id, workspace_id, code_number, is_chosen, is_checked, highlight_position, checked_at,
    checked_by_member_id, seen_photo_ids, source_text_hash, category, guarantees, state, city, district, published_at, changed_at, version)
SELECT id, workspace_id, code_number, true, true, 2, now(), id('m', 1), '{}', sha256('old'), category, '{}', state, city, district, now(), now(), 1
  FROM properties.properties WHERE id = id('i', 1);
INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, partners_authorization_id,
    partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, offered_at, offered_by_member_id, held_at, version)
VALUES (id('o', 4), id('a', 1), id('i', 1), 'everyone', id('iz', 2), 'signed/2', now(), id('m', 1), now(), id('m', 1), now(), 5);
-- Of the property that is lost.
INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, partners_authorization_id,
    partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, offered_at, offered_by_member_id, version)
VALUES (id('o', 5), id('a', 1), id('i', 5), 'everyone', id('iz', 4), 'signed/4', now(), id('m', 1), now(), id('m', 1), 1);
