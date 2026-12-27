-- What people did after the backup. Runs only in the current database.
UPDATE auth.users SET email = 'new@example.com', email_normalized = 'new@example.com', password_hash = 'new', marketing_revoked_at = now() WHERE id = id('u', 1);
UPDATE auth.users SET email = 'p1@example.com', email_normalized = 'p1@example.com' WHERE id = id('u', 2);
UPDATE auth.broker_profiles SET pix_key = 'new';
UPDATE auth.members SET role = 'admin' WHERE id = id('m', 1);
UPDATE auth.members SET role = 'owner' WHERE id = id('m', 2);
UPDATE auth.members SET deleted_at = now() WHERE id = id('m', 4);
UPDATE auth.recovery_codes SET used_at = now();
UPDATE auth.invitations SET deleted_at = now();
UPDATE auth.workspaces SET hold_days = 30;
INSERT INTO auth.person_events (id, user_id, event, channel, occurred_at) VALUES (id('p', 1), id('u', 1), 'password_changed', 'web', now()), (id('p', 2), id('u', 1), 'data_downloaded', 'web', now());
INSERT INTO auth.users (id, name, email, email_normalized, phone, password_hash, email_verified_at, phone_verified_at, created_at, updated_at)
VALUES (id('u', 9), 'Nova', 'n@example.com', 'n@example.com', '+5562900000019', 'x', now(), now(), now(), now());
INSERT INTO auth.previous_emails (user_id, email, replaced_at) VALUES (id('u', 1), 'old@example.com', now()), (id('u', 9), 'o9@example.com', now());
INSERT INTO auth.members (id, workspace_id, kind, user_id, role, created_at, updated_at) VALUES (id('m', 9), id('a', 1), 'agency', id('u', 9), 'broker', now(), now());
INSERT INTO auth.workspaces (id, name, holder_document_type, holder_document, created_at, updated_at)
VALUES (id('a', 9), 'Outra conta', 'cpf', '52998224725', now(), now());
INSERT INTO auth.members (id, workspace_id, user_id, role, created_at, updated_at) VALUES (id('m', 8), id('a', 9), id('u', 3), 'owner', now(), now());
INSERT INTO auth.rule_acceptances (id, workspace_id, member_id, workspace_name, text_version, hold_days, accepted_at)
SELECT id('n', n), id('a', 1), id('m', n), 'Conta Inventada', 1, 30, now() FROM unnest(ARRAY[3, 9]) n;

UPDATE customers.contacts SET name = 'Pessoa removida', whatsapp = '', email = NULL, rg = NULL, rg_issuer = NULL, street = NULL, city = NULL, notes = NULL,
       document_type = NULL, document = NULL, anonymized_at = now(), deleted_at = now(), version = 2 WHERE id = id('c', 1);
DELETE FROM customers.contact_data_facts WHERE contact_id = id('c', 1);
UPDATE customers.leads SET message = NULL WHERE id = id('l', 1);
UPDATE customers.lead_submissions SET page_url = NULL WHERE lead_id = id('l', 1);
UPDATE customers.contacts SET email = NULL, rg = NULL, rg_issuer = NULL, street = NULL, city = NULL, notes = NULL, document_type = NULL, document = NULL, version = 2
 WHERE id = id('c', 2);
DELETE FROM customers.deal_parties WHERE deal_id = id('d', 2) AND contact_id = id('c', 3);
DELETE FROM customers.deal_parties WHERE deal_id = id('d', 4) AND contact_id = id('c', 5);
UPDATE customers.deal_parties SET contact_id = id('c', 8) WHERE deal_id = id('d', 5);
UPDATE customers.deals SET deleted_at = now() WHERE id = id('d', 1);
UPDATE customers.contacts SET deleted_at = now(), version = 2 WHERE id = id('c', 3);
UPDATE customers.contacts SET document = '33333333333', ownership = 'broker', owner_member_id = id('m', 4), assignee_member_id = NULL, version = 2 WHERE id = id('c', 4);
UPDATE customers.contacts SET email = 'new@example.com', document = '55555555550', version = 2 WHERE id = id('c', 5);
UPDATE customers.contact_data_facts SET replaced_at = now(), kept_value = '\x01' WHERE contact_id = id('c', 5) AND block = 'document';
INSERT INTO customers.contact_data_facts (workspace_id, contact_id, block, member_id, recorded_at) VALUES (id('a', 1), id('c', 5), 'document', id('m', 1), now());
UPDATE customers.contacts SET deleted_at = now(), merged_into_id = id('c', 6), version = 2 WHERE id = id('c', 7);
UPDATE customers.contacts SET assignee_member_id = id('m', 4), version = 2 WHERE id = id('c', 6);
UPDATE customers.contacts SET assignee_member_id = NULL WHERE id = id('c', 8);
UPDATE customers.contacts SET assignee_member_id = id('m', 3), version = 2 WHERE id = id('c', 9);
UPDATE customers.contacts SET assignee_member_id = id('m', 9), version = 2 WHERE id = id('c', 8);
UPDATE customers.deals SET description = NULL WHERE id = id('d', 2);
UPDATE customers.deal_assignees SET user_id = id('u', 2) WHERE deal_id = id('d', 2);
UPDATE customers.activities SET deleted_at = now() WHERE id = id('v', 1);
INSERT INTO customers.activities (id, workspace_id, deal_id, kind, body, occurred_at, created_at, updated_at)
VALUES (id('v', 3), id('a', 1), id('d', 3), 'proposal', 'new', now(), now(), now());
INSERT INTO customers.hold_facts (id, workspace_id, deal_id, member_id, reason, activity_id, recorded_at, ended_at, ended_by_member_id)
VALUES (id('h', 1), id('a', 1), id('d', 3), id('m', 3), 'proposal', id('v', 3), now(), NULL, NULL),
       (id('h', 2), id('a', 1), id('d', 2), id('m', 3), 'documentation', NULL, now(), now(), id('m', 1));
INSERT INTO customers.ownership_requests (id, workspace_id, contact_id, from_member_id, to_member_id, side, requested_by_member_id, reason, status, created_at, answered_at, answered_by_member_id)
VALUES (id('q', 1), id('a', 1), id('c', 5), id('m', 3), NULL, 'broker', id('m', 3), 'why', 'refused', now(), now(), id('m', 1)),
       (id('q', 2), id('a', 1), id('c', 5), id('m', 3), NULL, 'agency', id('m', 1), NULL, 'open', now(), NULL, NULL);
INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, broker_member_id, requested_by_member_id, requested_by_user_id, reason, status, created_at, contest_until, contested_at, contested_by_member_id, contest_reason, attach_until, attachment_key, attachment_sha256, attached_at, attached_by_member_id, closed_at)
VALUES (id('er', 1), id('a', 1), id('c', 5), 'contact', id('m', 3), id('m', 1), id('u', 1), 'asked', 'open', now(), current_date, now(), id('m', 3), 'no', current_date + 10, NULL, NULL, NULL, NULL, NULL),
       (id('er', 2), id('a', 1), id('c', 5), 'contact', id('m', 3), id('m', 1), id('u', 1), 'asked', 'applied', now(), current_date, NULL, NULL, NULL, NULL, 'erasure-requests/a.pdf', decode(repeat('07', 32), 'hex'), now(), id('m', 1), now());
INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, block, broker_member_id, requested_by_member_id, requested_by_user_id, reason, status, created_at, contest_until)
VALUES (id('er', 3), id('a', 1), id('c', 5), 'block', 'rg', id('m', 3), id('m', 1), id('u', 1), 'asked', 'open', now(), current_date);
INSERT INTO customers.erasure_closings (workspace_id, request_id, deal_id, closing_id, closed_by_member_id, recorded_at, confirmed_at, confirmed_by_member_id)
VALUES (id('a', 1), id('er', 1), id('d', 4), id('cl', 4), id('m', 3), now(), NULL, NULL),
       (id('a', 1), id('er', 3), id('d', 3), id('cl', 3), id('m', 3), now(), NULL, NULL);
-- Request 1 asks about a deal closed after the backup. Request 3 asked about one reopened since.
UPDATE customers.deals SET closing_id = id('cl', 4), closed_on = current_date WHERE id = id('d', 4);
UPDATE customers.deals SET closing_id = NULL, closed_on = NULL WHERE id = id('d', 3);
UPDATE customers.erasure_requests SET question_since = now(), question_told_on = current_date, retained_until = current_date WHERE id = id('er', 1);
INSERT INTO customers.erased_accounts (workspace_id) VALUES (id('a', 9));
INSERT INTO auth.account_closures (id, workspace_id, user_id, asked_at, erase_from, member_ids, form_ids)
VALUES (id('z', 1), id('a', 9), id('u', 9), now(), now() + interval '30 days', ARRAY[id('m', 8)], '{}');
INSERT INTO customers.confirmed_erasures (workspace_id, contact_id, kind, item_id)
VALUES (id('a', 1), id('c', 5), 'property', id('i', 1));
INSERT INTO customers.erasure_request_emails (id, workspace_id, contact_id, member_id, day, next_attempt_at, sent_at)
VALUES (id('ee', 1), id('a', 1), id('c', 5), id('m', 3), current_date, now(), now());
INSERT INTO customers.owner_notices (id, workspace_id, member_id, contact_id, deal_id, kind, actor_member_id, fields, previous_value, occurred_at)
VALUES (id('n', 1), id('a', 1), id('m', 3), id('c', 5), id('d', 2), 'deal_moved', id('m', 1), '{}', NULL, now()),
       (id('n', 2), id('a', 1), id('m', 3), id('c', 5), NULL, 'contact_edited', id('m', 1), '{whatsapp}', 'secret', now());
INSERT INTO customers.owner_notice_emails (id, workspace_id, member_id, day, attempts, next_attempt_at, sent_at)
VALUES (id('ne', 1), id('a', 1), id('m', 3), current_date, 1, now(), now());
UPDATE customers.follow_ups SET deleted_at = now() WHERE id = id('w', 1);
UPDATE customers.deal_checklist_items SET deleted_at = now() WHERE id = id('k', 1);
UPDATE customers.contact_documents SET deleted_at = now(), file_name = '' WHERE id = id('b', 1);
INSERT INTO customers.lead_form_consents (workspace_id, form_id, version, text, created_at) VALUES (id('a', 1), id('f', 1), 2, 'second', now());
UPDATE customers.lead_forms SET consent_version = 2, is_active = false, public_key = id('key', 2), version = 2;

-- Broker 4 left: customer 10 went, 11 waits, 12 was created after the backup.
UPDATE customers.follow_ups SET assignee_id = NULL WHERE id = id('w', 2);
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, first_contact_on, legal_basis, version, created_at, updated_at, ownership, owner_member_id)
VALUES (id('c', 12), id('a', 1), 'person', 'Cliente 12', '+5562911111111', '{}', current_date, 'consent', 1, now(), now(), 'broker', id('m', 4));
INSERT INTO customers.deals (id, workspace_id, stage_id, position, version, created_at, updated_at) VALUES (id('d', 8), id('a', 1), id('g', 1), 8, 1, now(), now());
UPDATE customers.contacts SET email = 'new@example.com', transferred_at = now(), version = 2 WHERE id = id('c', 10);
UPDATE customers.deals SET property_title = 'new', transferred_at = now(), version = 2 WHERE id = id('d', 6);
DELETE FROM customers.deal_assignees WHERE user_id = id('u', 4);
INSERT INTO customers.departures (id, workspace_id, member_id, user_id, ended_by_member_id, left_at, hold_days)
VALUES (id('x', 1), id('a', 1), id('m', 4), id('u', 4), id('m', 1), now(), 90);
INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at)
VALUES (id('a', 1), id('x', 1), id('c', 10), now()), (id('a', 1), id('x', 1), id('c', 11), NULL), (id('a', 1), id('x', 1), id('c', 12), now());
INSERT INTO customers.departure_fields (workspace_id, departure_id, contact_id, block, changed_on, value)
VALUES (id('a', 1), id('x', 1), id('c', 10), 'name', NULL, NULL), (id('a', 1), id('x', 1), id('c', 11), 'email', current_date, '\x01'),
       (id('a', 1), id('x', 1), id('c', 12), 'name', NULL, NULL);
INSERT INTO customers.contact_documents (id, workspace_id, contact_id, kind, file_name, storage_key, content_type, size_bytes, created_at, updated_at)
VALUES (id('b', 3), id('a', 1), id('c', 10), 'other', 'new.pdf', 'key-3', 'application/pdf', 1, now(), now());
INSERT INTO customers.departure_files (workspace_id, departure_id, contact_id, document_id)
VALUES (id('a', 1), id('x', 1), id('c', 10), id('b', 2)), (id('a', 1), id('x', 1), id('c', 10), id('b', 3));
INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, held_by_proposal, held_by_documentation, held_until)
VALUES (id('a', 1), id('x', 1), id('d', 6), 'left', true, false, false, NULL), (id('a', 1), id('x', 1), id('d', 7), 'held', true, true, false, current_date + 90),
       (id('a', 1), id('x', 1), id('d', 8), 'left', true, false, false, NULL);
INSERT INTO customers.departure_settlements (workspace_id, departure_id, deal_id, property_title, was_seen, takes_commission)
VALUES (id('a', 1), id('x', 1), id('d', 7), 'old', true, true), (id('a', 1), id('x', 1), id('d', 8), NULL, false, true);
INSERT INTO customers.departure_commissions (id, workspace_id, departure_id, deal_id, percentage, recorded_at, recorded_by_member_id, answer, answered_at)
VALUES (id('k', 1), id('a', 1), id('x', 1), id('d', 8), 2.5, now(), id('m', 1), 'accepted', now());
INSERT INTO customers.departure_contests (workspace_id, departure_id, deal_id, reason, contested_at)
VALUES (id('a', 1), id('x', 1), id('d', 7), 'new', now());
-- One asked to be erased and was contested, and one the backup does not have still waits for the answer.
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, recorded_by_member_id,
    recorded_by_user_id, created_at, answer_until, answer, answered_at, contest_reason)
VALUES (id('r', 1), id('a', 1), id('x', 1), id('c', 10), 'erasure', NULL, id('m', 1), id('u', 1), now(), current_date + 10, 'contested', now(), 'new'),
       (id('r', 2), id('a', 1), id('x', 1), id('c', 12), 'erasure', '\x07', id('m', 1), id('u', 1), now(), current_date + 10, NULL, NULL, NULL);
-- Who left recorded that a customer asked: one was confirmed, and one the backup does not have waits.
INSERT INTO customers.broker_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, created_at, told_on, answer,
    answered_at, answered_by_member_id, answered_by_user_id, waits_for_copy)
VALUES (id('br', 1), id('a', 1), id('x', 1), id('c', 10), 'erasure', NULL, now(), current_date, 'done', now(), id('m', 1), id('u', 1), true),
       (id('br', 2), id('a', 1), id('x', 1), id('c', 12), 'erasure', '\x09', now(), current_date, NULL, NULL, NULL, NULL, false);
-- Deal 4 was held, and closed after the backup.
INSERT INTO customers.departure_deals (workspace_id, departure_id, deal_id, status, was_seen, held_by_proposal, held_by_documentation, held_until, ended_as, ended_at)
VALUES (id('a', 1), id('x', 1), id('d', 4), 'closed', true, true, false, current_date + 90, 'closed', now());
UPDATE customers.departure_deals SET follows_the_broker = true WHERE deal_id = id('d', 7);
INSERT INTO customers.follow_ups (id, workspace_id, contact_id, action, due_on, created_at, updated_at)
VALUES (id('w', 3), id('a', 1), id('c', 10), 'new', current_date, now(), now());
INSERT INTO customers.departure_follow_ups (workspace_id, departure_id, follow_up_id)
VALUES (id('a', 1), id('x', 1), id('w', 2)), (id('a', 1), id('x', 1), id('w', 3));
INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, content, checked_at)
VALUES (id('p', 1), id('a', 1), id('x', 1), id('c', 10), '\x01', now()), (id('p', 2), id('a', 1), id('x', 1), id('c', 12), '\x02', now());
-- One between who the backup has and who it does not have, which waits for both.
INSERT INTO customers.departure_referrals (workspace_id, departure_id, contact_id, referrer_id, content)
VALUES (id('a', 1), id('x', 1), id('c', 10), id('c', 12), '\x08');
INSERT INTO customers.departure_package_files (id, workspace_id, package_id, document_id, details, storage_key, sha256)
VALUES (id('q', 1), id('a', 1), id('p', 2), id('b', 3), '\x03', 'package-1', sha256('a'));
INSERT INTO customers.departure_package_fields (workspace_id, package_id, block, value) VALUES (id('a', 1), id('p', 2), 'name', '\x04');
INSERT INTO customers.departure_package_deals (workspace_id, departure_id, deal_id, content) VALUES (id('a', 1), id('x', 1), id('d', 8), '\x05');
UPDATE customers.departures SET told_at = now() WHERE id = id('x', 1);
UPDATE customers.departure_packages SET told_days = 7, warned_on = current_date, documents_erased_on = current_date, erased_blocks = '{document,files}'
 WHERE id = id('p', 1);
INSERT INTO customers.departure_wait_emails (id, user_id, day, attempts, next_attempt_at, sent_at)
VALUES (id('we', 1), id('u', 3), current_date, 1, now(), now());
-- Five arrived in the individual account: one is there, one was erased there, one was removed there, and
-- two were merged there, into the erased one and into the one who is there.
INSERT INTO customers.departure_contacts (workspace_id, departure_id, contact_id, left_at) VALUES (id('a', 1), id('x', 1), id('c', 9), now());
INSERT INTO customers.departure_fields (workspace_id, departure_id, contact_id, block, changed_on, value)
VALUES (id('a', 1), id('x', 1), id('c', 9), 'whatsapp', current_date, '\x07');
INSERT INTO customers.departure_packages (id, workspace_id, departure_id, contact_id, checked_at, arrived_at)
SELECT id('p', n), id('a', 1), id('x', 1), id('c', (ARRAY[9, 5, 8, 4, 6])[n - 2]), now(), now() FROM generate_series(3, 7) n;
INSERT INTO customers.contacts (id, workspace_id, contact_type, name, whatsapp, profiles, first_contact_on, legal_basis, version, created_at, updated_at, anonymized_at, deleted_at, merged_into_id)
SELECT id('c', n + 20), id('a', 2), 'person', 'Cliente', '', '{}', current_date, 'pre_contract', 1, now(), now(),
       CASE WHEN n = 4 THEN now() END, CASE WHEN n > 3 THEN now() END, CASE n WHEN 6 THEN id('c', 24) WHEN 7 THEN id('c', 23) END FROM generate_series(3, 7) n;
INSERT INTO customers.arrivals (workspace_id, contact_id, package_id, arrived_at, changes, missing_files, files_may_name_others)
SELECT id('a', 2), id('c', n + 20), id('p', n), now(), '{}', '{}', false FROM generate_series(3, 7) n;
-- 10 still waits for the broker, and the agency erased its copy.
UPDATE customers.departure_contacts SET original_erased_at = now(), document_hash = '\x09' WHERE contact_id = id('c', 10);
-- One who arrives again had asked to be erased, long ago.
INSERT INTO customers.departure_requests (id, workspace_id, departure_id, contact_id, kind, customer_name, recorded_by_member_id,
    recorded_by_user_id, created_at, answer_until, told_at, next_tell_at, erasure_request_id, contested_before, answer_at_most)
VALUES (id('r', 3), id('a', 1), id('x', 1), id('c', 9), 'erasure', '\x08', id('m', 1), id('u', 1), now() - interval '30 days', current_date - 20, now(), now(),
    id('er', 9), true, current_date - 15);
INSERT INTO customers.departure_package_deals (workspace_id, departure_id, deal_id, content, arrived_as)
VALUES (id('a', 1), id('x', 1), id('d', 6), NULL, gen_random_uuid()), (id('a', 1), id('x', 1), id('d', 7), '\x06', gen_random_uuid());

DELETE FROM finance.book_access;
INSERT INTO finance.book_access (workspace_id, book_id, member_id) VALUES (id('a', 1), id('o', 1), id('m', 2));
UPDATE finance.charge_emails SET sent_at = now();
UPDATE kernel.outbox SET processed_at = now();
-- The operation goes on without a file of 10, and gave up another decision.
INSERT INTO customers.departure_losses (id, workspace_id, departure_id, contact_id, document_id, files, reason, decided_by, decided_at, ended_at)
VALUES (id('l', 1), id('a', 1), id('x', 1), id('c', 10), id('b', 3), 1, 'lost', 'new', now(), NULL),
       (id('l', 2), id('a', 1), id('x', 1), id('c', 12), NULL, 2, 'by_hand', 'new', now(), now());
