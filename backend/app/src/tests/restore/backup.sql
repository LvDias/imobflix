-- Invented data, the same on both sides. a = account, u = person, m = membership, c = customer, d = deal, f = form.
CREATE FUNCTION id(prefix text, n int) RETURNS uuid LANGUAGE sql IMMUTABLE AS
$$ SELECT (md5(prefix || n))::uuid $$;

INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, email_verified_at, phone_verified_at, created_at, updated_at, marketing_consented_at)
SELECT id('u', n), 'Pessoa ' || n, 'p' || n || '@example.com', 'p' || n || '@example.com', '+556290000000' || n, 'old', now(), now(), now(), now(), now()
  FROM generate_series(1, 4) n;
INSERT INTO auth.workspaces (id, name, kind, holder_document_type, holder_document, hold_days, created_at, updated_at)
VALUES (id('a', 1), 'Conta Inventada', 'agency', 'cnpj', '11222333000181', 90, now(), now());
INSERT INTO auth.members (id, workspace_id, kind, user_id, role, created_at, updated_at)
SELECT id('m', n), id('a', 1), 'agency', id('u', n), (ARRAY['owner', 'admin', 'broker', 'broker'])[n], now(), now()
  FROM generate_series(1, 4) n;
INSERT INTO auth.broker_profiles (user_id, pix_key_type, pix_key, created_at, updated_at)
VALUES (id('u', 1), 'random', 'old', now(), now());
INSERT INTO auth.sessions (id, user_id, mobile, created_at, last_used_at) VALUES (id('s', 1), id('u', 1), false, now(), now());
INSERT INTO auth.password_recoveries (user_id, email_normalized, token_hash, created_at, expires_at)
VALUES (id('u', 1), 'p1@example.com', 'h', now(), now() + interval '1 day');
INSERT INTO auth.two_factors (id, user_id, encrypted_secret, last_used_step, created_at, enabled_at)
VALUES (id('t', 1), id('u', 1), '\x01', 1, now(), now());
INSERT INTO auth.recovery_codes (id, two_factor_id, code_hash, created_at) VALUES (id('r', 1), id('t', 1), 'h', now());
INSERT INTO auth.invitations (id, workspace_id, email, email_normalized, role, token_hash, invited_by, expires_at, created_at, updated_at)
VALUES (id('i', 1), id('a', 1), 'x@example.com', 'x@example.com', 'broker', 't', id('u', 1), now() + interval '7 days', now(), now());

-- 1 erased, 2 emptied, 3 removed, 4 takes the document of 3, 5 corrected, 6 and 7 merged, 8 and 9 swap brokers.
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, email, rg, rg_issuer, street, city, notes,
    document_type, document, profiles, first_contact_on, legal_basis, version, created_at, updated_at, ownership, owner_member_id, assignee_member_id)
SELECT id('c', n), id('a', 1), 'person', 'Cliente ' || n, '+5562911111111', 'old@example.com', 'old', 'old', 'old', 'old', 'old',
       'cpf', (ARRAY['11111111111', '22222222222', '33333333333', '44444444444', '55555555555', '66666666666', '66666666666', '88888888888', '88888888888'])[n],
       '{}', current_date, 'consent', 1, now(), now(),
       CASE WHEN n IN (1, 2, 3, 5) THEN 'broker' ELSE 'agency' END,
       CASE WHEN n IN (1, 2, 5) THEN id('m', 3) WHEN n = 3 THEN id('m', 4) END,
       CASE n WHEN 4 THEN id('m', 3) WHEN 7 THEN id('m', 4) WHEN 8 THEN id('m', 3) WHEN 9 THEN id('m', 4) END
  FROM generate_series(1, 9) n;
INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at)
VALUES (id('a', 1), id('c', 1), 'rg', id('m', 3), now()), (id('a', 1), id('c', 2), 'rg', id('m', 3), now()),
       (id('a', 1), id('c', 5), 'rg', id('m', 3), now()), (id('a', 1), id('c', 5), 'document', id('m', 3), now());
-- This runs also in versions from before simple_stage.
DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM information_schema.columns WHERE table_schema = 'customers' AND table_name = 'stages' AND column_name = 'simple_stage') THEN
        INSERT INTO customers.stages (id, workspace_id, kind, simple_stage, name, position, created_at, updated_at)
        VALUES (id('g', 1), id('a', 1), 'new', 'received', 'Novo', 0, now(), now());
    ELSE
        INSERT INTO customers.stages (id, workspace_id, kind, name, position, created_at, updated_at)
        VALUES (id('g', 1), id('a', 1), 'new', 'Novo', 0, now(), now());
    END IF;
END $$;
-- 1 removed with customer 3, 2 emptied and handed over, 3 unchanged, 4 lost customer 5, 5 was only of customer 3.
INSERT INTO customers.deals (id, workspace_id, stage_id, position, description, version, created_at, updated_at)
SELECT id('d', n), id('a', 1), id('g', 1), n, 'old', 1, now(), now() FROM generate_series(1, 5) n;
UPDATE customers.deals SET closing_id = id('cl', 3), closed_on = current_date WHERE id = id('d', 3);
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
VALUES (id('a', 1), id('d', 1), id('c', 3), 'buyer', 0), (id('a', 1), id('d', 2), id('c', 2), 'buyer', 0),
       (id('a', 1), id('d', 2), id('c', 3), 'seller', 1), (id('a', 1), id('d', 3), id('c', 5), 'buyer', 0),
       (id('a', 1), id('d', 4), id('c', 5), 'buyer', 0), (id('a', 1), id('d', 4), id('c', 6), 'seller', 1),
       (id('a', 1), id('d', 5), id('c', 3), 'buyer', 0);
INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position)
SELECT id('a', 1), id('d', n), id('u', 3), 0 FROM generate_series(1, 3) n;
-- 10 leaves with broker 4 and takes deal 6 and a file; 11 waits for deal 7.
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, email, document_type, document, profiles, first_contact_on,
    legal_basis, version, created_at, updated_at, ownership, owner_member_id)
SELECT id('c', n), id('a', 1), 'person', 'Cliente ' || n, '+5562911111111', 'old@example.com', 'cpf', n || '000000000', '{}', current_date,
       'consent', 1, now(), now(), 'broker', id('m', 4) FROM generate_series(10, 11) n;
INSERT INTO customers.deals (id, workspace_id, stage_id, position, property_title, version, created_at, updated_at)
SELECT id('d', n), id('a', 1), id('g', 1), n, 'old', 1, now(), now() FROM generate_series(6, 7) n;
INSERT INTO customers.deal_parties (workspace_id, deal_id, contact_id, role, position)
SELECT id('a', 1), id('d', n), id('c', n + 4), 'buyer', 0 FROM generate_series(6, 7) n;
INSERT INTO customers.deal_assignees (workspace_id, deal_id, user_id, position)
SELECT id('a', 1), id('d', n), id('u', 4), 0 FROM generate_series(6, 7) n;
-- In each of these, 1 was removed later and 2 was not.
INSERT INTO customers.activities (id, workspace_id, contact_id, kind, body, occurred_at, created_at, updated_at)
SELECT id('v', n), id('a', 1), id('c', 5), 'note', 'old', now(), now(), now() FROM generate_series(1, 2) n;
INSERT INTO customers.follow_ups (id, workspace_id, contact_id, assignee_id, action, due_on, created_at, updated_at)
SELECT id('w', n), id('a', 1), id('c', 5), id('u', 3), 'old', current_date, now(), now() FROM generate_series(1, 2) n;
INSERT INTO customers.deal_checklist_items (id, workspace_id, deal_id, text, done, position, created_at, updated_at)
SELECT id('k', n), id('a', 1), id('d', 3), 'old', false, n, now(), now() FROM generate_series(1, 2) n;
INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, content_type, size_bytes, created_at, updated_at)
SELECT id('b', n), id('a', 1), id('c', 5), 'other', 'old.pdf', 'key-' || n, 'application/pdf', 1, now(), now() FROM generate_series(1, 2) n;
INSERT INTO customers.lead_forms (id, workspace_id, public_key, name, intent, sites, is_active, consent_version, version, created_at, updated_at)
VALUES (id('f', 1), id('a', 1), id('key', 1), 'Site', 'buy', '{https://example.com}', true, 1, 1, now(), now());
INSERT INTO customers.lead_form_consents (workspace_id, form_id, version, text, created_at) VALUES (id('a', 1), id('f', 1), 1, 'first', now());
INSERT INTO customers.leads (id, workspace_id, contact_id, deal_id, intent, message, received_at, created_at, updated_at)
VALUES (id('l', 1), id('a', 1), id('c', 1), id('d', 3), 'buy', 'old', now(), now(), now()),
       (id('l', 2), id('a', 1), id('c', 5), id('d', 3), 'buy', 'old', now(), now(), now());
INSERT INTO customers.lead_submissions (lead_id, workspace_id, form_id, submission_id, consent_version, page_url, accepted_at)
SELECT id('l', n), id('a', 1), id('f', 1), id('z', n), 1, 'https://example.com/old', now() FROM generate_series(1, 2) n;

INSERT INTO finance.books (id, workspace_id, name, kind, version) VALUES (id('o', 1), id('a', 1), 'Livro', 'business', 1);
INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES (id('a', 1), id('o', 1), id('m', 3));
INSERT INTO finance.charge_emails (id, workspace_id, user_id, day, attempts, next_attempt_at)
VALUES (id('e', 1), id('a', 1), id('u', 1), current_date, 0, now());
INSERT INTO kernel.outbox (id, workspace_id, event_type, payload, occurred_at, attempts, next_attempt_at)
VALUES (id('q', 1), id('a', 1), 'x', '{}', now(), 0, now());
-- The version of the backup may have no such table.
DO $$ BEGIN
    IF to_regclass('customers.confirmed_erasures') IS NOT NULL THEN
        INSERT INTO customers.confirmed_erasures (workspace_id, contact_id, kind, item_id)
        VALUES (id('a', 1), id('c', 5), 'property', id('i', 2));
    END IF;
END $$;
