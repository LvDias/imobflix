-- The site of account 1 at the backup, the same on both sides, with properties 1 to 3 on it. Runs after modules_backup.sql.
INSERT INTO sites.sites (id, workspace_id, user_id, is_on, accent, turned_on_at, version, created_at, updated_at)
VALUES (id('s', 1), id('a', 1), id('u', 1), true, 'black', '2026-01-01T12:00Z', 1, now(), now());
INSERT INTO sites.addresses VALUES ('endereco-um', id('s', 1), id('a', 1), true, '2026-01-01T12:00Z');
INSERT INTO sites.templates VALUES (id('t', 1), id('a', 1), 'Antigo', '{"format": 1, "accent": "black"}', 1, now(), now());
INSERT INTO sites.retired_addresses VALUES ('\x01', '2026-01-01T12:00Z');
-- A request that no e-mail had told yet.
INSERT INTO customers.site_lead_notices VALUES (id('a', 1), '2026-01-01T12:00Z', NULL);
INSERT INTO properties.site_listings (property_id, workspace_id, code_number, title, is_chosen, is_checked, checked_at,
    checked_by_member_id, seen_photo_ids, source_text_hash, category, sale_price_cents, guarantees, state, city, district, published_at, changed_at, version)
SELECT id('i', n), id('a', 1), n, 'old', true, true, now(), id('m', 1), '{}', sha256('old'), 'house', 100, '{}', 'GO', 'Cidade', 'Bairro', now(), now(), 1
  FROM generate_series(1, 3) n;
INSERT INTO properties.site_listing_photos (public_key, workspace_id, property_id, photo_id)
SELECT id('sp', n), id('a', 1), id('i', p.n_property), id('if', n) FROM (VALUES (1, 1), (2, 2)) p (n, n_property);
