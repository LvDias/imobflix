-- Everything here is invented. @leaver@, @colleague@, @owner@: members; @leaver_user@, @colleague_user@: their users.
\set QUIET 1
BEGIN;
CREATE TEMP TABLE people ON COMMIT DROP AS
  SELECT n, gen_random_uuid() AS id, n <= @customers@ AS leaves FROM generate_series(1, 2 * @customers@) n;
CREATE UNIQUE INDEX ON people (n);
INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, email, profiles, notes, first_contact_on,
    legal_basis, ownership, owner_member_id, assignee_member_id, created_at, updated_at)
  SELECT id, '@workspace@', 1, 'person', 'Cliente Inventado ' || n, '+55629' || lpad(n::text, 8, '0'), 'cliente' || n || '@example.com',
    '{}', 'nota inventada', current_date, 'pre_contract', 'broker', m, m, now(), now()
  FROM people, LATERAL (SELECT CASE WHEN leaves THEN '@leaver@'::uuid ELSE '@colleague@' END AS m) who;
CREATE TEMP TABLE cards ON COMMIT DROP AS
  SELECT n, gen_random_uuid() AS id, n <= @deals@ AS leaves FROM generate_series(1, 2 * @deals@) n;
INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, property_title, value_cents, created_at, updated_at)
  SELECT d.id, s.workspace_id, 1, s.id, n * 1048576::bigint, 'Casa inventada ' || n, 50000000, now(), now()
  FROM cards d JOIN customers.stages s ON s.workspace_id = '@workspace@' AND s.kind = 'new' AND s.deleted_at IS NULL;
-- The deals of each one start at their first customer.
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
  SELECT '@workspace@', d.id, p.id, 'buyer', 0 FROM cards d
  JOIN people p ON p.n = CASE WHEN d.leaves THEN d.n ELSE d.n - @deals@ + @customers@ END;
INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position)
  SELECT '@workspace@', id, CASE WHEN leaves THEN '@leaver_user@'::uuid ELSE '@colleague_user@' END, 0 FROM cards;
-- One in ten deals had a proposal: it is held, and its customer with it.
INSERT INTO customers.hold_facts (id, workspace_id, deal_id, member_id, reason, recorded_at)
  SELECT gen_random_uuid(), '@workspace@', id, '@leaver@', 'proposal', now() FROM cards WHERE leaves AND n % 10 = 0;
INSERT INTO customers.activities (id, workspace_id, contact_id, deal_id, author_id, kind, body, occurred_at, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@'::uuid, p.id, NULL::uuid, '@leaver_user@'::uuid, 'note', 'conversa inventada', now(), now(), now()
  FROM people p, generate_series(1, 2) WHERE leaves
  UNION ALL SELECT gen_random_uuid(), '@workspace@'::uuid, NULL, d.id, '@leaver_user@'::uuid, 'note', 'conversa inventada', now(), now(), now()
  FROM cards d, generate_series(1, 2) WHERE leaves;
INSERT INTO customers.follow_ups (id, workspace_id, contact_id, assignee_id, action, due_on, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@', id, '@leaver_user@', 'Ligar', current_date + 7, now(), now() FROM people WHERE leaves AND n % 3 = 0;
INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, content_type, size_bytes, created_at,
    updated_at, sender_member_id)
  SELECT gen_random_uuid(), '@workspace@', id, 'other', 'inventado.pdf', gen_random_uuid()::text, 'application/pdf', 1000, now(), now(), '@leaver@'
  FROM people WHERE leaves AND n % 5 = 0;
-- One in 25 has an open request to erase, as many as in the measurement of ADR 0003.
INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, requested_by_member_id, requested_by_user_id,
    reason, created_at, contest_until)
  SELECT gen_random_uuid(), '@workspace@', id, 'contact', '@leaver@', '@owner@', '@owner_user@', 'pedido inventado', now(), current_date + 10
  FROM people WHERE leaves AND n % 25 = 1;

-- Twenty times the properties of who leaves, in the same agency. Theirs name only the customers of the leaver.
CREATE TEMP TABLE homes ON COMMIT DROP AS
  SELECT n, gen_random_uuid() AS id, n <= @properties@ AS leaves FROM generate_series(1, 20 * @properties@) n;
CREATE TEMP TABLE links ON COMMIT DROP AS
  SELECT h.id AS home, k, p.id AS contact FROM homes h, generate_series(0, 1) k, people p
  WHERE p.n = CASE WHEN h.leaves THEN 0 ELSE @customers@ END + 1 + (h.n * 7 + k * @customers@ / 2) % @customers@;
INSERT INTO properties.code_counters SELECT '@workspace@', 20 * @properties@ WHERE @properties@ > 0;
INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, category, status, title,
    title_is_manual, guarantees, state, city, district, reference_points, private_notes, version, created_at, updated_at, belongs_to,
    captor_member_id)
  SELECT id, '@workspace@', gen_random_uuid(), n, m, 'sale_and_rent', 'apartment', 'available', 'Imóvel inventado ' || n, true, '{}', 'GO',
    'Goiânia', 'Bueno', '{}', 'nota inventada', 1, now(), now(), CASE WHEN n % 2 = 0 THEN 'captor' ELSE 'agency' END, m
  FROM homes, LATERAL (SELECT CASE WHEN leaves THEN '@leaver@'::uuid ELSE '@colleague@' END AS m) who;
INSERT INTO properties.owners SELECT '@workspace@', home, contact, '@leaver@', now() FROM links;
INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, starts_on,
    registered_by_member_id, created_at)
  SELECT id, '@workspace@', id, gen_random_uuid(), 'sale', 'Corretora Inventada', false, '2026-01-01', '@leaver@', now() FROM homes;
INSERT INTO properties.authorization_signers SELECT '@workspace@', home, contact FROM links;
INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, kind, starts_on, term_started_on, rent_cents, due_day,
    registered_by_member_id, created_at)
  SELECT id, '@workspace@', id, gen_random_uuid(), 'residential', '2024-01-01', '2024-01-01', 250000, 5, '@leaver@', now()
  FROM homes WHERE n % 3 = 0;
INSERT INTO properties.rental_parties SELECT '@workspace@', home, contact, CASE k WHEN 0 THEN 'landlord' ELSE 'tenant' END
  FROM links JOIN properties.rentals r ON r.id = home;
INSERT INTO properties.rental_controls (workspace_id, rental_id, first_month, charged_month, turned_on_by_member_id, created_at, updated_at)
  SELECT '@workspace@', id, '2025-01-01', 'current', '@leaver@', now(), now() FROM properties.rentals WHERE workspace_id = '@workspace@';
INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, fee_cents, contract_rent_cents, contract_fee_cents,
    rent_receiver, due_on, created_at)
  SELECT '@workspace@', r.id, m, 250000, 25000, 250000, 25000, 'broker', m::date + 4, now()
  FROM properties.rentals r, generate_series(date '2025-01-01', date '2025-12-01', interval '1 month') m WHERE workspace_id = '@workspace@';
INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, action_id, kind, happened_on, amount_cents, contact_id,
    recorded_by_member_id, created_at)
  SELECT gen_random_uuid(), workspace_id, m.rental_id, month, gen_random_uuid(), kind, due_on, 225000,
    CASE kind WHEN 'transfer' THEN (SELECT contact_id FROM properties.rental_parties p WHERE p.rental_id = m.rental_id AND role = 'landlord') END,
    '@leaver@', now()
  FROM properties.rental_months m, unnest(ARRAY['receipt', 'transfer']) kind WHERE workspace_id = '@workspace@';
COMMIT;
ANALYZE;
