-- One row for each thing that is not as it should be after the script.
SELECT what FROM (VALUES
('people keep the new e-mail, password, consent and Pix key', (SELECT array_agg(concat_ws(' ', email, password_hash, marketing_revoked_at IS NOT NULL) ORDER BY phone) FROM auth.users)
    = ARRAY['new@example.com new t', 'p1@example.com old f', 'p3@example.com old f', 'p4@example.com old f'] AND (SELECT pix_key FROM auth.broker_profiles) = 'new'),
('everyone can still be verified', (SELECT bool_and(email_verified_at IS NOT NULL AND phone_verified_at IS NOT NULL) FROM auth.users)),
('sessions and links are over', (SELECT bool_and(ended_at IS NOT NULL) FROM auth.sessions) AND NOT EXISTS (SELECT 1 FROM auth.password_recoveries)),
('a used code stays used', (SELECT bool_and(used_at IS NOT NULL) FROM auth.recovery_codes)),
('roles and departures stay', (SELECT array_agg(role || ' ' || (deleted_at IS NOT NULL)::text ORDER BY n) FROM auth.members JOIN generate_series(1, 4) n ON id = id('m', n))
    = ARRAY['admin false', 'owner false', 'broker false', 'broker true']),
('the cancelled invitation stays cancelled', (SELECT bool_and(deleted_at IS NOT NULL) FROM auth.invitations)),
('the deadline, the acceptance and the person''s record stay', (SELECT hold_days FROM auth.workspaces) = 30
    AND (SELECT array_agg(id) FROM auth.rule_acceptances) = ARRAY[id('n', 3)] AND EXISTS (SELECT 1 FROM auth.person_events)),
('a version that does not know the copy of the own data gets no event of it', NOT EXISTS (SELECT 1 FROM auth.person_events WHERE event = 'data_downloaded')),
('an erased customer stays erased', (SELECT name = 'Pessoa removida' AND num_nonnulls(email, rg, street, notes, document) = 0 AND anonymized_at IS NOT NULL FROM customers.contacts WHERE id = id('c', 1))
    AND NOT EXISTS (SELECT 1 FROM customers.contact_data_facts WHERE contact_id = id('c', 1))
    AND (SELECT message IS NULL FROM customers.leads WHERE id = id('l', 1)) AND (SELECT page_url IS NULL FROM customers.lead_submissions WHERE lead_id = id('l', 1))),
('R3: what was emptied stays empty', (SELECT deleted_at IS NULL AND num_nonnulls(email, rg, rg_issuer, street, city, notes, document, document_type) = 0 FROM customers.contacts WHERE id = id('c', 2))),
('R2: a removed customer and deal stay removed', (SELECT deleted_at IS NOT NULL FROM customers.contacts WHERE id = id('c', 3))
    AND (SELECT deleted_at IS NOT NULL FROM customers.deals WHERE id = id('d', 1))
    AND NOT EXISTS (SELECT 1 FROM customers.deal_parties WHERE deal_id = id('d', 2) AND contact_id = id('c', 3))),
('R2: what was removed around a customer stays removed', (SELECT array_agg(deleted_at IS NOT NULL ORDER BY id = id('v', 2)) FROM customers.activities) = '{t,f}'
    AND (SELECT array_agg(deleted_at IS NOT NULL ORDER BY id = id('w', 2)) FROM customers.follow_ups) = '{t,f}'
    AND (SELECT array_agg(deleted_at IS NOT NULL ORDER BY id = id('k', 2)) FROM customers.deal_checklist_items) = '{t,f}'
    AND (SELECT array_agg(deleted_at IS NOT NULL ORDER BY id = id('b', 2)) FROM customers.contact_documents) = '{t,f}'),
('R4: the document of a removed customer goes to the other one', (SELECT document = '33333333333' AND owner_member_id = id('m', 4) FROM customers.contacts WHERE id = id('c', 4))),
('a corrected value keeps the one of the backup, the document does not', (SELECT email = 'old@example.com' AND rg = 'old' AND document = '55555555550' FROM customers.contacts WHERE id = id('c', 5))),
('the document goes with who recorded it', (SELECT array_agg((member_id = id('m', 1))::text || ' ' || (replaced_at IS NULL)::text ORDER BY member_id = id('m', 1)) FROM customers.contact_data_facts
    WHERE contact_id = id('c', 5) AND block = 'document') = ARRAY['false false', 'true true']),
('a merge is undone without giving access', (SELECT deleted_at IS NULL AND assignee_member_id = id('m', 4) FROM customers.contacts WHERE id = id('c', 7))
    AND (SELECT assignee_member_id IS NULL AND document = '66666666666' FROM customers.contacts WHERE id = id('c', 6))),
('two customers that changed brokers', (SELECT assignee_member_id = id('m', 3) FROM customers.contacts WHERE id = id('c', 9))
    AND (SELECT assignee_member_id = id('m', 9) FROM customers.contacts WHERE id = id('c', 8))),
('an emptied deal stays empty, with who attends it now', (SELECT description IS NULL AND deleted_at IS NULL FROM customers.deals WHERE id = id('d', 2))
    AND (SELECT array_agg(user_id) FROM customers.deal_assignees WHERE deal_id = id('d', 2)) = ARRAY[id('u', 2)]),
('what nobody touched is as in the backup', (SELECT description = 'old' AND deleted_at IS NULL FROM customers.deals WHERE id = id('d', 3))
    AND (SELECT message = 'old' FROM customers.leads WHERE id = id('l', 2)) AND EXISTS (SELECT 1 FROM customers.contact_data_facts WHERE contact_id = id('c', 5))),
('R1: the form keeps its key, its state and both texts', (SELECT consent_version = 2 AND NOT is_active AND public_key = id('key', 2) FROM customers.lead_forms)
    AND (SELECT array_agg(version || ' ' || text ORDER BY version) FROM customers.lead_form_consents) = ARRAY['1 first', '2 second']),
('finance access taken away stays away and a new one does not come', NOT EXISTS (SELECT 1 FROM finance.book_access)),
('who left stays out, with the customer and the deal as they left', (SELECT transferred_at IS NOT NULL AND email = 'new@example.com' FROM customers.contacts WHERE id = id('c', 10))
    AND (SELECT transferred_at IS NOT NULL AND property_title = 'new' FROM customers.deals WHERE id = id('d', 6))
    AND (SELECT transferred_at IS NULL FROM customers.contacts WHERE id = id('c', 11)) AND NOT EXISTS (SELECT 1 FROM customers.deal_assignees WHERE user_id = id('u', 4))
    AND (SELECT count(*) = 1 AND bool_and(hold_days = 90 AND member_id = id('m', 4)) FROM customers.departures)),
('what goes is the list of the departure', (SELECT array_agg(contact_id) FROM customers.departure_contacts WHERE original_erased_at IS NOT NULL AND document_hash = '\x09') = ARRAY[id('c', 10)]
    AND (SELECT array_agg(contact_id = id('c', 10) ORDER BY contact_id = id('c', 10)) FROM customers.departure_contacts) = '{f,f,t}'
    AND (SELECT array_agg(block || ' ' || (value IS NOT NULL)::text ORDER BY block) FROM customers.departure_fields) = ARRAY['email true', 'name false', 'whatsapp true']
    AND (SELECT array_agg(document_id) FROM customers.departure_files) = ARRAY[id('b', 2)]
    AND (SELECT array_agg(status || ' ' || (held_until IS NOT NULL)::text ORDER BY status) FROM customers.departure_deals) = ARRAY['closed true', 'held true', 'left false']
    AND (SELECT follows_the_broker FROM customers.departure_deals WHERE deal_id = id('d', 7))
    AND (SELECT array_agg(follow_up_id) FROM customers.departure_follow_ups) = ARRAY[id('w', 2)]),
('the commission and the contest are as they are now, also of a deal the backup does not have',
    (SELECT array_agg(deal_id) FROM customers.departure_commissions WHERE answer = 'accepted' AND percentage = 2.5) = ARRAY[id('d', 8)]
    AND (SELECT array_agg(reason) FROM customers.departure_contests) = ARRAY['new']),
('what a customer asked for stays asked and answered, also one the backup does not have',
    (SELECT array_agg(contact_id::text || coalesce(answer, ' waits') ORDER BY created_at, id) FROM customers.departure_requests)
    = ARRAY[id('c', 9) || ' waits', id('c', 10) || 'contested', id('c', 12) || ' waits']),
('what who left recorded for a customer stays confirmed or waiting, also of one the backup does not have',
    (SELECT array_agg(contact_id::text || coalesce(answer, ' waits') || waits_for_copy::text ORDER BY answer) FROM customers.broker_requests)
    = ARRAY[id('c', 10) || 'donetrue', id('c', 12) || ' waitsfalse']),
('who arrives again and asked to be erased has the whole term again, and the broker is told again',
    (SELECT answer_until = current_date + 10 AND num_nonnulls(told_at, next_tell_at, answer_at_most) = 0 AND contested_before FROM customers.departure_requests WHERE id = id('r', 3))),
('what waits for the broker is whole, also of a customer the backup does not have',
    (SELECT array_agg(content ORDER BY content) FROM customers.departure_packages WHERE content IS NOT NULL) = ARRAY['\x01', '\x02']::bytea[]
    AND (SELECT array_agg(storage_key) FROM customers.departure_package_files) = ARRAY['package-1']
    AND (SELECT array_agg(value) FROM customers.departure_package_fields) = ARRAY['\x04']::bytea[]
    AND (SELECT array_agg(content ORDER BY content) FROM customers.departure_package_deals) = ARRAY['\x05', '\x06']::bytea[]
    AND (SELECT bool_and(arrived_as IS NULL) FROM customers.departure_package_deals)),
('who referred whom still goes with the broker, also of a customer the backup does not have',
    (SELECT array_agg(content) FROM customers.departure_referrals WHERE contact_id = id('c', 10) AND referrer_id = id('c', 12)) = ARRAY['\x08']::bytea[]),
('the files that the operation goes on without are as they are now',
    (SELECT array_agg(id ORDER BY files) FROM customers.departure_losses WHERE decided_by = 'new' AND (ended_at IS NULL) = (files = 1)) = ARRAY[id('l', 1), id('l', 2)]),
('of who arrived after the backup, only the ones still there are copied again',
    (SELECT array_agg(id) FROM customers.departure_packages WHERE arrived_at IS NOT NULL) = ARRAY[id('p', 5)]),
('who was erased there is known as erased, and not as arrived',
    (SELECT bool_and(erased_at IS NOT NULL AND arrived_at IS NULL) AND count(*) = 2 FROM customers.departure_packages WHERE id IN (id('p', 4), id('p', 6)))),
('nobody is in charge of what they had to do', (SELECT assignee_id IS NULL FROM customers.follow_ups WHERE id = id('w', 2)) AND (SELECT assignee_id IS NOT NULL FROM customers.follow_ups WHERE id = id('w', 1))),
('the documents erased at the end of the wait stay erased, and who was told is not told again',
    (SELECT warned_on IS NOT NULL AND documents_erased_on IS NOT NULL AND erased_blocks = '{document,files}' AND told_days = 7
       FROM customers.departure_packages WHERE id = id('p', 1))
    AND (SELECT count(*) FROM customers.departure_wait_emails WHERE sent_at IS NOT NULL) = 1
    AND (SELECT told_at IS NOT NULL FROM customers.departures WHERE id = id('x', 1))),
('the files of an account erased since are still looked for', (SELECT array_agg(workspace_id) FROM customers.erased_accounts) = ARRAY[id('a', 9)]),
('nothing sent goes out again', (SELECT bool_and(processed_at IS NOT NULL) FROM kernel.outbox) AND (SELECT bool_and(sent_at IS NOT NULL) FROM finance.charge_emails))
) checks (what, ok) WHERE ok IS NOT TRUE;
