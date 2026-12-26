-- Everything here is invented: 200 departures of one agency, 60,000 customers and 8,000 deals in them. The first is the largest.
\set QUIET 1
BEGIN;
CREATE TEMP TABLE leavers ON COMMIT DROP AS
  SELECT n, gen_random_uuid() AS id, gen_random_uuid() AS member, gen_random_uuid() AS person,
    now() - (10 + n * 5) * interval '1 day' AS left_at FROM generate_series(1, 200) n;
CREATE UNIQUE INDEX ON leavers (n);
CREATE TEMP TABLE people ON COMMIT DROP AS
  SELECT n, gen_random_uuid() AS id, CASE WHEN n <= 5000 THEN 1 ELSE 2 + n % 199 END AS leaver FROM generate_series(1, 60000) n;
CREATE UNIQUE INDEX ON people (n);
-- One in fifty is still held, and one in ten was lost before the departure.
CREATE TEMP TABLE cards ON COMMIT DROP AS
  SELECT c.n, gen_random_uuid() AS id, p.id AS contact, l.id AS departure, l.left_at, c.n % 50 = 3 AS is_held, c.n % 10 = 0 AS was_lost
  FROM generate_series(1, 8000) c(n)
  JOIN people p ON p.n = CASE WHEN c.n <= 2000 THEN c.n ELSE 3000 + c.n END
  JOIN leavers l ON l.n = p.leaver;
ANALYZE people;
ANALYZE cards;

INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, created_at, updated_at)
  SELECT person, 'Corretor Inventado ' || n, person || '@example.com', person || '@example.com', '+5511900000000', 'inventado', left_at, left_at
  FROM leavers;
INSERT INTO auth.members (id, workspace_id, user_id, role, kind, created_at, updated_at, deleted_at)
  SELECT member, '@workspace@', person, 'broker', 'agency', left_at - interval '90 days', left_at, left_at FROM leavers;
INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at, hold_days, told_at)
  SELECT id, '@workspace@', member, person, member, left_at, 60, left_at FROM leavers;

INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, email, profiles, notes, first_contact_on,
    legal_basis, ownership, owner_member_id, assignee_member_id, transferred_at, created_at, updated_at)
  SELECT p.id, '@workspace@', 1, 'person', 'Cliente Inventado ' || p.n, '+55629' || lpad(p.n::text, 8, '0'), 'cliente' || p.n || '@example.com',
    '{}', 'nota inventada', l.left_at::date - 30, 'pre_contract', 'broker', l.member, l.member, l.left_at, l.left_at - interval '30 days', l.left_at
  FROM people p JOIN leavers l ON l.n = p.leaver;
-- 40 erasures to confirm.
INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at, items_told_on)
  SELECT '@workspace@', l.id, p.id, l.left_at, CASE WHEN p.n % 1500 = 0 THEN current_date END
  FROM people p JOIN leavers l ON l.n = p.leaver;

INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, property_title, value_cents, transferred_at, created_at, updated_at)
  SELECT c.id, '@workspace@', 1, s.id, c.n * 1048576::bigint, 'Casa inventada ' || c.n, 50000000, CASE WHEN NOT is_held THEN left_at END,
    left_at - interval '30 days', left_at
  FROM cards c JOIN customers.stages s ON s.workspace_id = '@workspace@' AND s.kind = 'new' AND s.deleted_at IS NULL;
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
  SELECT '@workspace@', id, contact, 'buyer', 0 FROM cards;
INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, held_by_proposal, held_by_documentation,
    follows_the_broker, held_until)
  SELECT '@workspace@', departure, id, CASE WHEN is_held THEN 'held' ELSE 'left' END, true, is_held, false, true,
    CASE WHEN is_held THEN current_date + 30 END FROM cards;
INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, property_title, was_seen, takes_commission, contestable_as,
    contestable_on)
  SELECT '@workspace@', departure, id, 'Casa inventada ' || n, true, NOT was_lost, CASE WHEN was_lost THEN 'lost' END,
    CASE WHEN was_lost THEN left_at::date - 5 END FROM cards;
-- One in 200 has none. One in five was disagreed with, and most of those got another, which was accepted.
INSERT INTO customers.departure_commissions (id, workspace_id, departure_id, deal_id, amount_cents, recorded_at, recorded_by_member_id,
    answer, answered_at)
  SELECT gen_random_uuid(), '@workspace@', departure, id, 100000, left_at + interval '1 day', '@owner@',
    CASE WHEN n % 5 = 1 THEN 'disagreed' ELSE 'accepted' END, left_at + interval '2 days'
  FROM cards WHERE NOT was_lost AND n % 200 <> 7;
INSERT INTO customers.departure_commissions (id, workspace_id, departure_id, deal_id, amount_cents, recorded_at, recorded_by_member_id,
    answer, answered_at)
  SELECT gen_random_uuid(), '@workspace@', departure, id, 150000, left_at + interval '3 days', '@owner@', 'accepted', left_at + interval '4 days'
  FROM cards WHERE NOT was_lost AND n % 5 = 1 AND n % 100 <> 1;
INSERT INTO customers.departure_contests (workspace_id, departure_id, deal_id, reason, amount_cents, contested_at, answer, answered_at,
    answered_by_member_id)
  SELECT '@workspace@', departure, id, 'motivo inventado', 70000, left_at + interval '1 day', CASE WHEN is_answered THEN 'refused' END,
    CASE WHEN is_answered THEN left_at + interval '2 days' END, CASE WHEN is_answered THEN '@owner@'::uuid END
  FROM (SELECT *, n % 100 <> 10 AS is_answered FROM cards WHERE was_lost) c;
-- 30 of 2,000 are open.
INSERT INTO customers.broker_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, created_at, told_on, answer,
    answered_at, answered_by_member_id, answered_by_user_id)
  SELECT gen_random_uuid(), '@workspace@', l.id, p.id, 'erasure', CASE WHEN is_open THEN '\x00'::bytea END, l.left_at, current_date,
    CASE WHEN NOT is_open THEN 'done' END, CASE WHEN NOT is_open THEN now() END, CASE WHEN NOT is_open THEN '@owner@'::uuid END,
    CASE WHEN NOT is_open THEN '@owner_user@'::uuid END
  FROM (SELECT *, n <= 900 AS is_open FROM people WHERE n % 30 = 0) p JOIN leavers l ON l.n = p.leaver;
COMMIT;
-- What autovacuum does by itself in an account that grew over the years.
VACUUM (ANALYZE);
