-- One large book, all invented: 50,000 entries in 5 years, half of them in 10 credit cards, with invoices paid until
-- last month and purchases of the next 12 months.
\set QUIET 1
BEGIN;
CREATE TEMP TABLE plastic ON COMMIT DROP AS SELECT k, gen_random_uuid() AS id FROM generate_series(0, 9) k;
INSERT INTO finance.cards (id, workspace_id, book_id, name, limit_cents, closing_day, due_day, version)
  SELECT id, '@workspace@', '@book@', 'Cartão inventado ' || k, 90000000000, 28, 10, 1 FROM plastic;
-- The month of the invoice: a purchase after day 28 is in the next one.
CREATE TEMP TABLE bought ON COMMIT DROP AS
  SELECT n, p.id AS card, day, (date_trunc('month', day) + interval '27 days'
      + CASE WHEN extract(day FROM day) > 28 THEN interval '1 month' ELSE interval '0' END)::date AS closing_on
  FROM generate_series(1, 25000) n JOIN plastic p ON p.k = n % 10,
    LATERAL (SELECT current_date + 365 - n * 2190 / 25000 AS day) d;
CREATE TEMP TABLE paid ON COMMIT DROP AS
  SELECT card, closing_on, gen_random_uuid() AS id FROM (SELECT DISTINCT card, closing_on FROM bought) b
  WHERE closing_on < current_date - 30;
INSERT INTO finance.invoice_payments (id, workspace_id, book_id, card_id, closing_on, paid_on, account_id)
  SELECT id, '@workspace@', '@book@', card, closing_on, closing_on + 12, '@account@' FROM paid;
CREATE TEMP TABLE kinds ON COMMIT DROP AS
  SELECT id, entry_group, row_number() OVER (PARTITION BY entry_group = 'expense' ORDER BY id) - 1 AS k,
    count(*) OVER (PARTITION BY entry_group = 'expense') AS total, row_number() OVER (ORDER BY id) - 1 AS of_all, count(*) OVER () AS everyone
  FROM finance.categories WHERE book_id = '@book@' AND deleted_at IS NULL;
INSERT INTO finance.entries (id, workspace_id, book_id, entry_group, category_id, entry_date, description, payment_method, card_id,
    invoice_payment_id, amount_cents, status, frequency, origin, version)
  SELECT gen_random_uuid(), '@workspace@', '@book@', 'expense', c.id, b.day, 'Compra inventada ' || n, 'credit_card', b.card, p.id,
    1000 + n, CASE WHEN p.id IS NULL THEN 'pending' ELSE 'settled' END, 'once', 'manual', 1
  FROM bought b JOIN kinds c ON c.entry_group = 'expense' AND c.k = b.n % c.total LEFT JOIN paid p USING (card, closing_on);
INSERT INTO finance.entries (id, workspace_id, book_id, entry_group, category_id, entry_date, description, payment_method, account_id,
    amount_cents, status, frequency, origin, version)
  SELECT gen_random_uuid(), '@workspace@', '@book@', c.entry_group, c.id, current_date - n * 1825 / 25000, 'Lançamento inventado ' || n, 'pix',
    '@account@', 1000 + n, CASE WHEN n % 40 = 0 THEN 'pending' ELSE 'settled' END, 'once', 'manual', 1
  FROM generate_series(1, 25000) n JOIN kinds c ON c.of_all = n % c.everyone;
-- One in 50 was moved to the next invoice, as the screen lets.
INSERT INTO finance.invoice_moves (workspace_id, book_id, entry_id, card_id, entry_date, billed_on)
  SELECT workspace_id, book_id, id, card_id, entry_date, entry_date + 5 FROM finance.entries
  WHERE book_id = '@book@' AND card_id IS NOT NULL AND status = 'pending' AND amount_cents % 50 = 0;
COMMIT;
