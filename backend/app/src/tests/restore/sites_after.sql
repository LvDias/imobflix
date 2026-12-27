-- After the backup: 1 left the site with its property, 2 was taken off it and has another state, 3 has another price and another district, and the
-- site is off, with another address. Runs only in the current database, after modules_after.sql.
DELETE FROM properties.site_listings WHERE property_id = id('i', 1);
UPDATE properties.site_listings SET is_chosen = false, title = 'new', state = 'SP', version = 2 WHERE property_id = id('i', 2);
UPDATE properties.site_listings SET sale_price_cents = 200, district = 'Outro', title = 'new', highlight_position = 1, version = 2
 WHERE property_id = id('i', 3);
UPDATE sites.sites SET is_on = false, turned_on_at = NULL, off_reason = 'broker', headline = 'new', look = '{"format": 1}', version = 2;
UPDATE sites.templates SET name = 'Novo', version = 2;
UPDATE sites.addresses SET is_current = false;
INSERT INTO sites.addresses VALUES ('endereco-dois', id('s', 1), id('a', 1), true, '2026-01-02T12:00Z');
INSERT INTO sites.retired_addresses VALUES ('\x02', '2026-01-02T12:00Z');
UPDATE customers.site_lead_notices SET waiting_since = NULL, last_sent_at = '2026-01-01T12:01Z';
-- Of an account that is lost, with a property that is lost too.
INSERT INTO sites.sites (id, workspace_id, user_id, is_on, accent, turned_on_at, version, created_at, updated_at)
VALUES (id('s', 9), id('a', 99), id('u', 9), true, 'blue', now(), 1, now(), now());
INSERT INTO sites.templates VALUES (id('t', 9), id('a', 99), 'Perdido', '{"format": 1, "accent": "blue"}', 1, now(), now());
INSERT INTO sites.addresses VALUES ('endereco-nove', id('s', 9), id('a', 99), true, now());
INSERT INTO properties.site_listings (property_id, workspace_id, code_number, is_chosen, is_checked, checked_at,
    checked_by_member_id, seen_photo_ids, source_text_hash, category, guarantees, state, city, district, published_at, changed_at, version)
VALUES (id('i', 5), id('a', 1), 5, true, true, now(), id('m', 1), '{}', sha256('old'), 'house', '{}', 'GO', 'Cidade', 'Bairro', now(), now(), 1);
