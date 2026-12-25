-- Everything here is invented. @workspace@, @member@, @user@, @book@ and @account@ are of the one account.
\set QUIET 1
BEGIN;
CREATE TEMP TABLE people ON COMMIT DROP AS SELECT n, gen_random_uuid() AS id FROM generate_series(1, 3000) n;
CREATE UNIQUE INDEX ON people (n);
CREATE TEMP TABLE homes ON COMMIT DROP AS SELECT n, gen_random_uuid() AS id FROM generate_series(1, 300) n;
-- 250 open deals, 500 closed and 1,250 lost. The first customer is the full one.
CREATE TEMP TABLE cards ON COMMIT DROP AS
  SELECT n, gen_random_uuid() AS id, CASE WHEN n <= 250 THEN 'open' WHEN n <= 750 THEN 'closed' ELSE 'lost' END AS ending,
    now() - CASE WHEN n <= 250 THEN n % 120 ELSE n * 1095 / 2000 END * interval '1 day' AS since,
    CASE WHEN n <= 10 OR n BETWEEN 251 AND 280 THEN 1 ELSE 2 + n * 7 % 2999 END AS person
  FROM generate_series(1, 2000) n;

INSERT INTO customers.contacts (id, workspace_id, version, contact_type, name, whatsapp, email, birth_date, city, state, profiles, notes,
    first_contact_on, source, legal_basis, created_at, updated_at)
  SELECT id, '@workspace@', 1, 'person', 'Cliente Inventado ' || n, '+55629' || lpad(n::text, 8, '0'), 'cliente' || n || '@example.com',
    date '1950-01-01' + n * 7, 'Goiânia', 'GO', ARRAY[(ARRAY['buyer', 'seller', 'investor'])[1 + n % 3]], 'nota inventada',
    current_date - n * 1095 / 3000, (ARRAY['organic', 'ad', 'site'])[1 + n % 3], 'pre_contract',
    now() - n * interval '8 hours', now() - n * interval '8 hours' FROM people;
INSERT INTO customers.labels (id, workspace_id, name, color, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@', 'Etiqueta ' || n, 'blue', now(), now() FROM generate_series(1, 8) n;
INSERT INTO customers.contact_labels
  SELECT '@workspace@', p.id, l.id FROM people p
  JOIN (SELECT id, row_number() OVER (ORDER BY id) AS k FROM customers.labels WHERE workspace_id = '@workspace@') l
    ON l.k IN (1 + p.n % 8, 1 + p.n % 5) WHERE p.n % 3 > 0;

INSERT INTO customers.deals (id, workspace_id, version, stage_id, position, property_title, property_id, value_cents, closing_id, closed_on,
    fee_percentage, loss_reason, created_at, updated_at)
  SELECT c.id, '@workspace@', 1, s.id, c.n * 1048576::bigint, 'Casa inventada ' || c.n, h.id, 50000000,
    CASE ending WHEN 'closed' THEN gen_random_uuid() END, CASE ending WHEN 'closed' THEN since::date END,
    CASE ending WHEN 'closed' THEN 5 END, CASE ending WHEN 'lost' THEN 'no_answer' END, since, since
  FROM cards c JOIN (SELECT id, CASE WHEN kind IN ('closed', 'lost') THEN kind ELSE 'open' END AS ending,
      row_number() OVER (PARTITION BY kind IN ('closed', 'lost') ORDER BY position) - 1 AS k,
      count(*) OVER (PARTITION BY kind IN ('closed', 'lost')) AS total, kind
    FROM customers.stages WHERE workspace_id = '@workspace@' AND deleted_at IS NULL) s USING (ending)
  LEFT JOIN homes h ON c.n % 3 = 0 AND h.n = 1 + c.n % 300
  WHERE ending <> 'open' OR s.k = c.n % s.total;
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
  SELECT '@workspace@', c.id, p.id, 'buyer', 0 FROM cards c JOIN people p ON p.n = c.person;
INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position) SELECT '@workspace@', id, '@user@', 0 FROM cards;
INSERT INTO customers.activities (id, workspace_id, contact_id, author_id, kind, body, occurred_at, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@', p.id, '@user@', (ARRAY['note', 'call', 'message'])[1 + k % 3], 'conversa inventada', moment, moment, moment
  FROM people p, generate_series(1, 200) k, LATERAL (SELECT now() - (p.n + k * 5) % 1095 * interval '1 day' AS moment) t
  WHERE p.n = 1 OR k <= 2;
INSERT INTO customers.activities (id, workspace_id, deal_id, author_id, kind, body, occurred_at, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@', id, '@user@', (ARRAY['note', 'call', 'message'])[k], 'conversa inventada', since, since, since
  FROM cards, generate_series(1, 3) k;
-- 60 late, 12 of today, 428 to come and the others done. The full customer has one in 200.
INSERT INTO customers.follow_ups (id, workspace_id, contact_id, assignee_id, action, due_on, completed_at, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@', p.id, '@user@', 'Ligar', day, CASE WHEN f > 500 THEN day + time '15:00' END, now(), now()
  FROM generate_series(1, 6000) f
  JOIN people p ON p.n = CASE WHEN f % 200 = 0 OR f <= 5 THEN 1 ELSE 2 + f * 7 % 2999 END,
  LATERAL (SELECT (now() AT TIME ZONE 'America/Sao_Paulo')::date + CASE WHEN f <= 60 THEN -1 - f % 30 WHEN f <= 72 THEN 0
    WHEN f <= 500 THEN 1 + f % 90 ELSE -1 - f % 1095 END AS day) d;
INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, content_type, size_bytes, created_at,
    updated_at, sender_member_id)
  SELECT gen_random_uuid(), '@workspace@', id, 'other', 'inventado.pdf', gen_random_uuid()::text, 'application/pdf', 1000, now(), now(), '@member@'
  FROM people, generate_series(1, 20) k WHERE n = 1 OR (n % 3 = 0 AND k = 1);

INSERT INTO finance.commissions (id, workspace_id, deal_id, closing_id, closed_on, sale_value_cents, fee_cents, fee_percentage, status,
    book_id, amount_cents, reviewed_at, version)
  SELECT gen_random_uuid(), workspace_id, id, closing_id, closed_on, value_cents, 2500000, 5, CASE WHEN is_new THEN 'to_review' ELSE 'confirmed' END,
    CASE WHEN NOT is_new THEN '@book@'::uuid END, CASE WHEN NOT is_new THEN 2500000 END, CASE WHEN NOT is_new THEN now() END, 1
  FROM (SELECT *, row_number() OVER (ORDER BY closed_on DESC, id) <= 20 AS is_new FROM customers.deals
    WHERE workspace_id = '@workspace@' AND closing_id IS NOT NULL) d;
INSERT INTO finance.entries (id, workspace_id, book_id, entry_group, category_id, entry_date, description, payment_method, amount_cents,
    status, frequency, origin, origin_id, version)
  SELECT gen_random_uuid(), k.workspace_id, '@book@', 'income', c.id, k.closed_on, 'Comissão inventada', 'pix', 2500000,
    'settled', 'once', 'commission', k.id, 1
  FROM finance.commissions k, (SELECT id FROM finance.categories WHERE book_id = '@book@' AND entry_group = 'income' ORDER BY id LIMIT 1) c
  WHERE k.book_id = '@book@' AND k.status = 'confirmed';
INSERT INTO finance.entries (id, workspace_id, book_id, entry_group, category_id, entry_date, description, payment_method, account_id,
    amount_cents, status, frequency, origin, version)
  SELECT gen_random_uuid(), '@workspace@', '@book@', c.entry_group, c.id, current_date - (n * 1095 / 19520), 'Lançamento inventado ' || n,
    'pix', '@account@', 1000 + n, CASE WHEN n % 40 = 0 THEN 'pending' ELSE 'settled' END, 'once', 'manual', 1
  FROM generate_series(1, 19520) n
  JOIN (SELECT *, row_number() OVER (ORDER BY id) - 1 AS k, count(*) OVER () AS total FROM finance.categories
    WHERE book_id = '@book@' AND deleted_at IS NULL) c ON c.k = n % c.total;
INSERT INTO finance.recurring_charges (id, workspace_id, book_id, name, payment_method, amount_cents, frequency, due_day, notice_day,
    category_id, responsible_id, is_active, notify, starts_on, paid_until, version)
  SELECT gen_random_uuid(), '@workspace@', '@book@', 'Cobrança inventada ' || n, 'pix', 10000, 'monthly', 10 + n, 5 + n, c.id, '@member@',
    true, true, current_date - 1095, current_date - 20, 1
  FROM generate_series(1, 15) n, (SELECT id FROM finance.categories WHERE book_id = '@book@' AND entry_group = 'expense' ORDER BY id LIMIT 1) c;

INSERT INTO properties.code_counters VALUES ('@workspace@', 300);
INSERT INTO properties.properties (id, workspace_id, action_id, code_number, registered_by_member_id, purpose, category, status, title,
    title_is_manual, sale_price_cents, rent_cents, private_area, bedrooms, bathrooms, parking_spaces, guarantees, state, city, district,
    zip_code, street, street_number, reference_points, description, private_notes, version, created_at, updated_at)
  SELECT id, '@workspace@', gen_random_uuid(), n, '@member@', 'sale_and_rent', 'apartment',
    CASE WHEN n <= 60 THEN 'rented' WHEN n <= 100 THEN 'sold' ELSE 'available' END, 'Imóvel inventado ' || n, true, 50000000, 250000, 80, 3, 2,
    1, '{}', 'GO', 'Goiânia', 'Bairro ' || n % 20, '74000' || lpad((n % 50)::text, 3, '0'), 'Rua Inventada', n::text, '{}',
    repeat('Descrição inventada. ', 20), 'nota inventada', 1, now() - n * interval '3 days', now() - n * interval '3 days' FROM homes;
INSERT INTO properties.history (id, workspace_id, property_id, kind, sections, changed_by_member_id, changed_at)
  SELECT gen_random_uuid(), '@workspace@', id, 'registered', '{}', '@member@', now() - n * interval '3 days' FROM homes;
CREATE TEMP TABLE links ON COMMIT DROP AS
  SELECT h.n, h.id AS home, k, p.id AS contact FROM homes h, generate_series(0, 1) k, people p
  WHERE p.n = CASE WHEN h.n % 15 = 0 AND k = 0 THEN 1 ELSE 2 + (h.n * 7 + k * 1500) % 2999 END;
INSERT INTO properties.owners SELECT '@workspace@', home, contact, '@member@', now() FROM links WHERE k = 0;
INSERT INTO properties.photos (id, workspace_id, property_id, file_id, action_id, sent_by_member_id, batch_id, batch_place, position, status,
    content_type, sha256, size_bytes, versions_bytes, version_widths, version_heights, attempts, next_attempt_at, created_at, updated_at)
  SELECT gen_random_uuid(), '@workspace@', id, gen_random_uuid(), gen_random_uuid(), '@member@', id, k, k, 'ready', 'image/jpeg',
    sha256(convert_to(n || ' ' || k, 'UTF8')), 3000000, 1500000, '{320,640,1024,1920}', '{240,480,768,1440}', 1, now(), now(), now()
  FROM homes, generate_series(1, 10) k;
INSERT INTO properties.authorizations (id, workspace_id, property_id, action_id, purpose, given_to, is_exclusive, starts_on, ends_on,
    registered_by_member_id, created_at)
  SELECT id, '@workspace@', id, gen_random_uuid(), 'sale', 'Corretora Inventada', false, current_date - 360, current_date + n, '@member@', now()
  FROM homes;
INSERT INTO properties.authorization_signers SELECT '@workspace@', home, contact FROM links WHERE k = 0;
INSERT INTO properties.rentals (id, workspace_id, property_id, action_id, kind, starts_on, term_started_on, ends_on, rent_cents, due_day,
    rent_receiver, fee_percentage, fee_base, transfer_day, registered_by_member_id, created_at)
  SELECT id, '@workspace@', id, gen_random_uuid(), 'residential', first, first, current_date + n * 10, 250000, 5, 'broker', 10, 'rent', 10,
    '@member@', now()
  FROM homes, LATERAL (SELECT (date_trunc('month', now()) - interval '23 months')::date AS first) f WHERE n <= 60;
INSERT INTO properties.rental_parties SELECT '@workspace@', home, contact, CASE k WHEN 0 THEN 'landlord' ELSE 'tenant' END
  FROM links WHERE n <= 60;
INSERT INTO properties.rental_controls (workspace_id, rental_id, first_month, charged_month, turned_on_by_member_id, created_at, updated_at)
  SELECT '@workspace@', id, starts_on, 'current', '@member@', now(), now() FROM properties.rentals WHERE workspace_id = '@workspace@';
-- 24 months, the last two open.
INSERT INTO properties.rental_months (workspace_id, rental_id, month, rent_cents, fee_cents, contract_rent_cents, contract_fee_cents,
    rent_receiver, due_on, transfer_day, created_at)
  SELECT '@workspace@', r.id, m, 250000, 25000, 250000, 25000, 'broker', m::date + 4, 10, now()
  FROM properties.rentals r, generate_series(r.starts_on, r.starts_on + interval '23 months', interval '1 month') m
  WHERE workspace_id = '@workspace@';
INSERT INTO properties.rental_month_records (id, workspace_id, rental_id, month, action_id, kind, happened_on, amount_cents, contact_id,
    recorded_by_member_id, created_at)
  SELECT gen_random_uuid(), m.workspace_id, m.rental_id, month, gen_random_uuid(), kind, due_on,
    CASE kind WHEN 'receipt' THEN 250000 ELSE 225000 END, CASE kind WHEN 'transfer' THEN p.contact_id END, '@member@', now()
  FROM properties.rental_months m JOIN properties.rental_parties p ON p.rental_id = m.rental_id AND p.role = 'landlord',
    unnest(ARRAY['receipt', 'transfer']) kind
  WHERE m.workspace_id = '@workspace@' AND month < date_trunc('month', now()) - interval '1 month';
COMMIT;
-- What autovacuum does by itself in an account that grew in three years.
VACUUM (ANALYZE);
