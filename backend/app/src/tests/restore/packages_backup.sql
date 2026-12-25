-- 50 to 61 are properties of broker 4, each owned by the customer of the same number. Runs after backup.sql.
-- 50 waits and 51 has arrived, but for one photo. 52 to 57 waited or were not copied, and 60 and 61 too.
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, first_contact_on, legal_basis, version, created_at, updated_at,
    ownership, owner_member_id, transferred_at)
SELECT id('c', n), id('a', 1), 'person', 'Cliente ' || n, '+5562911111111', '{}', current_date, 'consent', 1, now(), now(),
       'broker', id('m', 4), now() - interval '20 days' FROM generate_series(50, 61) n;
INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at, hold_days)
VALUES (id('x', 1), id('a', 1), id('m', 4), id('u', 4), id('m', 1), now() - interval '20 days', 90);
INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at)
SELECT id('a', 1), id('x', 1), id('c', n), now() - interval '20 days' FROM generate_series(50, 61) n;
CREATE FUNCTION a_property(n int, account int, code int) RETURNS void LANGUAGE sql AS $$
INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, category, status, title, title_is_manual,
    sale_price_cents, guarantees, state, city, district, street, reference_points, version, created_at, updated_at)
VALUES (id('i', n), id('a', account), id('ia', n), code, id('m', 4), 'sale', 'house', 'available', 'old', false,
        100, '{}', 'GO', 'Cidade', 'Bairro', 'street ' || n, '{}', 1, now(), now()) $$;
SELECT a_property(n, 1, n) FROM generate_series(50, 61) n WHERE n NOT IN (58, 59);
SELECT a_property(151, 2, 1);
UPDATE properties.properties SET belongs_to = 'captor', captor_member_id = id('m', 4), leaving_since = now() - interval '20 days',
       transferred_at = now() - interval '20 days' WHERE workspace_id = id('a', 1);
INSERT INTO properties.owners SELECT id('a', 1), p.id, id('c', p.code_number), id('m', 4), now() FROM properties.properties p WHERE p.workspace_id = id('a', 1);
INSERT INTO properties.documents
SELECT id('id', n), id('a', 1), id('i', n), 'other', 'old', 'property-documents/' || n, 'application/pdf', 10, id('m', 4), now() FROM generate_series(50, 61) n WHERE n NOT IN (58, 59);
INSERT INTO properties.history
SELECT id('ih', n), id('a', 1), id('i', n), 'registered', NULL, NULL, '{}', id('m', 4), now() FROM generate_series(50, 61) n WHERE n NOT IN (58, 59);
-- The backup does not say that 56 left.
INSERT INTO properties.departure_properties (workspace_id, departure_id, property_id, left_at)
SELECT id('a', 1), id('x', 1), id('i', n), now() - interval '20 days' FROM generate_series(50, 61) n WHERE n NOT IN (56, 58, 59);
-- Each package has a document, a photo and its owner.
CREATE FUNCTION a_package(n int) RETURNS void LANGUAGE sql AS $$
INSERT INTO properties.departure_packages (id, workspace_id, departure_id, property_id, content, checked_at)
VALUES (id('pk', n), id('a', 1), id('x', 1), id('i', n), 'sealed', now());
INSERT INTO properties.departure_package_people VALUES (id('a', 1), id('pk', n), id('c', n), 'owner', id('i', n));
INSERT INTO properties.departure_package_files (id, workspace_id, package_id, kind, of_id, details, storage_key, sha256, size_bytes)
SELECT id('pf-' || kind, n), id('a', 1), id('pk', n), kind, id('of', n), 'sealed', 'departure-property-packages/' || kind || n, sha256('a'), 1
  FROM unnest(ARRAY['document', 'photo']) kind $$;
CREATE FUNCTION an_arrival(n int) RETURNS void LANGUAGE sql AS $$
UPDATE properties.departure_packages SET content = NULL, arrived_at = now(), arrived_as = id('i', n + 100) WHERE id = id('pk', n);
DELETE FROM properties.departure_package_files WHERE package_id = id('pk', n) AND kind = 'document';
INSERT INTO properties.arrivals (workspace_id, property_id, package_id, arrived_at, missing_files) VALUES (id('a', 2), id('i', n + 100), id('pk', n), now(), '{}') $$;
SELECT a_package(n) FROM unnest(ARRAY[50, 51, 54, 57, 60]) n;
SELECT an_arrival(51);
