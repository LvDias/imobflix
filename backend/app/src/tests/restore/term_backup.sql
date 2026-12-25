-- 31 to 42 left with broker 4 more than 30 days ago. Each has a deal, a comment and a file; 36 and 37 share one deal too.
-- 39 shares theirs with 43, and 40 with 44.
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, rg, profiles, first_contact_on, legal_basis, version,
    created_at, updated_at, ownership, owner_member_id, transferred_at)
SELECT id('c', n), id('a', 1), 'person', 'Cliente ' || n, '+5562911111111', 'old', '{}', current_date, 'consent', 1, now(), now(),
       'broker', id('m', 4), now() - interval '20 days' FROM generate_series(31, 42) n;
INSERT INTO customers.deals (id, workspace_id, stage_id, position, property_title, description, version, created_at, updated_at, transferred_at)
SELECT id('d', n), id('a', 1), id('g', 1), n, 'old', 'old', 1, now(), now(), now() - interval '20 days' FROM generate_series(31, 42) n;
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
SELECT id('a', 1), id('d', n), id('c', n), 'buyer', 0 FROM generate_series(31, 42) n;
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position) VALUES (id('a', 1), id('d', 36), id('c', 37), 'seller', 1);
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, first_contact_on, legal_basis, version, created_at, updated_at)
SELECT id('c', n), id('a', 1), 'person', 'Cliente ' || n, '+5562911111111', '{}', current_date, 'consent', 1, now(), now() FROM unnest(ARRAY[43, 44]) n;
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
SELECT id('a', 1), id('d', n - 4), id('c', n), 'seller', 1 FROM unnest(ARRAY[43, 44]) n;
INSERT INTO customers.activities (id, workspace_id, contact_id, kind, body, occurred_at, created_at, updated_at)
SELECT id('v', n), id('a', 1), id('c', n), 'note', 'old', now(), now(), now() FROM generate_series(31, 42) n;
INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, content_type, size_bytes, created_at, updated_at)
SELECT id('b', n), id('a', 1), id('c', n), 'other', 'old.pdf', 'key-' || n, 'application/pdf', 1, now(), now() FROM generate_series(31, 42) n;
INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at, hold_days)
VALUES (id('x', 1), id('a', 1), id('m', 4), id('u', 4), id('m', 1), now() - interval '20 days', 90);
-- The backup does not say that 33 left.
INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at)
SELECT id('a', 1), id('x', 1), id('c', n), now() - interval '20 days' FROM generate_series(31, 42) n WHERE n <> 33;
INSERT INTO customers.departure_fields (workspace_id, departure_id, contact_id, block)
SELECT id('a', 1), id('x', 1), id('c', n), 'rg' FROM generate_series(31, 42) n WHERE n <> 33;
INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id)
SELECT id('a', 1), id('x', 1), id('c', n), id('b', n) FROM generate_series(31, 42) n WHERE n <> 33;
INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, held_by_proposal, held_by_documentation)
SELECT id('a', 1), id('x', 1), id('d', n), 'left', true, false, false FROM generate_series(31, 42) n;
-- 32, 38 and 42 were not copied yet.
INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at)
SELECT id('p', n), id('a', 1), id('x', 1), id('c', n), '\x01', now() FROM generate_series(31, 42) n WHERE n NOT IN (32, 33, 38, 42);
INSERT INTO customers.departure_package_files (id, workspace_id, package_id, document_id, details, storage_key, sha256)
SELECT id('q', n), id('a', 1), id('p', n), id('b', n), '\x02', 'package-' || n, sha256('a') FROM generate_series(31, 42) n WHERE n NOT IN (32, 33, 38, 42);
INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, value)
SELECT id('a', 1), id('p', n), 'rg', '\x03' FROM generate_series(31, 42) n WHERE n NOT IN (32, 33, 38, 42);
INSERT INTO customers.departure_package_deals (workspace_id, departure_id, deal_id, content)
SELECT id('a', 1), id('x', 1), id('d', n), '\x04' FROM generate_series(31, 42) n WHERE n NOT IN (32, 33, 38, 42);
-- The copy of 35 had already gone by the term, and its document still found them.
UPDATE customers.departure_contacts SET original_erased_at = now(), document_hash = '\x09' WHERE contact_id = id('c', 35);
