-- Used only by erase-account.md, as the owner of the tables. Checked by backend/app/src/tests/account_closure.rs.
-- One transaction: if anything fails, nothing is applied. The preview has ROLLBACK in the last line and no LOCK TABLE.
BEGIN;
SET LOCAL lock_timeout = '10s';
-- An invitation created or accepted meanwhile ends before this starts, or finds the account closed.
LOCK TABLE auth.invitations, auth.members IN SHARE ROW EXCLUSIVE MODE;
CREATE TEMP TABLE asked ON COMMIT DROP AS
SELECT :'step'::text AS step, :'person'::uuid AS person, :'asked_at'::timestamptz AS asked_at;
CREATE TEMP TABLE done (what text, how_many bigint) ON COMMIT DROP;

DO $$ DECLARE
    request asked%ROWTYPE;
    closure auth.account_closures%ROWTYPE;
    account uuid;
    was_closed boolean;
    is_suspended boolean;
    blocks text[] := '{}';
    members uuid[];
    forms uuid[];
    changed bigint;
    mine uuid[];
    target text;
    -- Everything of an account, whole. Who refers to another table comes before it. What stays, or only loses the
    -- person, is in the step itself. The test fails on a table or a column that nobody decided about.
    of_account CONSTANT text[] := ARRAY[
        'assistant.account_choices', 'assistant.conversation_records', 'assistant.messages',
        'assistant.person_acceptances', 'assistant.personal_book_choices', 'assistant.conversations',
        'dashboards.dashboards',
        'properties.catalogue_offer_photos', 'properties.catalogue_audiences', 'properties.catalogue_accesses',
        'properties.catalogue_offers', 'properties.ad_texts', 'properties.arrivals', 'properties.authorization_events', 'properties.authorization_signers',
        'properties.departure_losses', 'properties.departure_package_files', 'properties.departure_package_people',
        'properties.departure_package_rentals', 'properties.departure_properties', 'properties.development_files', 'properties.development_history',
        'properties.documents', 'properties.history', 'properties.owners', 'properties.site_listing_photos',
        'properties.site_listings', 'properties.photos', 'properties.photo_logos',
        'properties.price_changes', 'properties.price_list_changes', 'properties.price_list_prices', 'properties.referrals',
        'properties.rental_controls', 'properties.rental_earlier_amounts', 'properties.rental_events', 'properties.rental_files',
        'properties.rental_month_events', 'properties.rental_month_records', 'properties.rental_parties',
        'properties.side_requests', 'properties.unit_history', 'properties.unit_reservations', 'properties.units',
        'properties.authorizations', 'properties.departure_packages',
        'properties.floor_plans', 'properties.price_lists', 'properties.rental_adjustments',
        'properties.rental_months', 'properties.developments', 'properties.rentals', 'properties.developers',
        'properties.properties',
        'finance.account_balances', 'finance.account_moves', 'finance.actions', 'finance.assets', 'finance.book_access', 'finance.budget_amounts', 'finance.card_debts',
        'finance.card_previous_days', 'finance.charge_emails', 'finance.charge_payments', 'finance.commissions',
        'finance.confirmed_import_entries', 'finance.confirmed_imports',
        'finance.imported_lines', 'finance.invoice_moves', 'finance.loan_payments', 'finance.opening_balances',
        'finance.reserve_goals', 'finance.statement_imports', 'finance.budgets', 'finance.entries', 'finance.loans',
        'finance.recurring_charges', 'finance.rental_fees', 'finance.invoice_payments', 'finance.subcategories', 'finance.transfers',
        'finance.accounts', 'finance.cards', 'finance.categories', 'finance.books',
        'customers.arrivals', 'customers.broker_requests', 'customers.closing_owners',
        'customers.confirmed_erasures', 'customers.contact_data_facts', 'customers.contact_labels',
        'customers.contract_templates',
        'customers.deal_assignees', 'customers.deal_checklist_items', 'customers.deal_labels',
        'customers.deal_parties', 'customers.departure_commissions', 'customers.departure_contests',
        'customers.departure_deals', 'customers.departure_fields', 'customers.departure_files',
        'customers.departure_follow_ups', 'customers.departure_losses', 'customers.departure_package_deals',
        'customers.departure_package_fields', 'customers.departure_package_files', 'customers.departure_referrals',
        'customers.departure_requests',
        'customers.erasure_closings', 'customers.erasure_request_emails', 'customers.hold_facts',
        'customers.lead_submissions', 'customers.owner_notice_emails', 'customers.owner_notices',
        'customers.ownership_requests', 'customers.property_searches', 'customers.referrals', 'customers.activities', 'customers.contact_documents',
        'customers.departure_contacts', 'customers.departure_packages', 'customers.departure_settlements',
        'customers.erasure_requests', 'customers.follow_ups', 'customers.labels', 'customers.lead_form_consents',
        'customers.leads', 'customers.contacts', 'customers.deals', 'customers.departures', 'customers.lead_forms',
        'customers.site_lead_notices', 'customers.stages',
        'billing.subscriptions', 'billing.usage_records',
        'catalogue.blocks', 'catalogue.daily_totals', 'catalogue.participants', 'catalogue.readings', 'catalogue.showings',
        'auth.account_exports', 'auth.invitations', 'auth.rule_acceptances'
    ];
    of_person CONSTANT text[] := ARRAY[
        'customers.departure_wait_emails', 'auth.broker_profiles', 'auth.contact_changes', 'auth.creci_case_views', 'auth.creci_check_events',
        'auth.creci_checks', 'auth.morning_emails', 'auth.notices', 'auth.platform_entries', 'auth.platform_members', 'auth.password_recoveries', 'auth.recovery_links', 'auth.person_events', 'auth.terms_acceptances', 'auth.terms_emails',
        'auth.terms_notices', 'auth.two_factors', 'auth.verification_codes', 'auth.previous_emails', 'auth.sessions'
    ];
BEGIN
    SELECT * INTO STRICT request FROM asked;

    IF request.step = 'close' THEN
        SELECT deleted_at IS NOT NULL INTO was_closed FROM auth.users WHERE id = request.person FOR UPDATE;
        -- Closed without a row: a restore to a version that had no such table. The row is written again. Nothing else
        -- may close a login with deleted_at, or this step would take that person for one who asked to leave.
        IF was_closed IS NULL OR was_closed AND EXISTS (
            SELECT 1 FROM auth.account_closures WHERE user_id = request.person AND withdrawn_at IS NULL) THEN
            RAISE EXCEPTION 'nothing changed: nobody has this id, or the account is already closed';
        END IF;
        -- Null for who only takes part in accounts of others: then only the login closes. Also an account that already lost
        -- its owner: a plain restore takes away again who had left, before this step.
        SELECT m.workspace_id INTO account FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id
         WHERE m.user_id = request.person AND m.role = 'owner' AND m.kind = 'individual'
         ORDER BY m.deleted_at IS NOT NULL OR w.deleted_at IS NOT NULL LIMIT 1;
        -- Closing frees the e-mail and the phone for a new sign-up, which would get around the suspension.
        SELECT suspended_at IS NOT NULL INTO is_suspended FROM auth.workspaces WHERE id = account FOR SHARE;
        IF is_suspended THEN
            blocks := blocks || 'the account is suspended'::text;
        END IF;
        IF EXISTS (SELECT 1 FROM auth.platform_members WHERE user_id = request.person AND removed_at IS NULL) THEN
            blocks := blocks || 'the person is in our team'::text;
        END IF;
        IF EXISTS (SELECT 1 FROM auth.members WHERE user_id = request.person AND kind = 'agency') THEN
            blocks := blocks || 'the person is or was in an agency'::text;
        END IF;
        IF EXISTS (SELECT 1 FROM customers.departures WHERE user_id = request.person) THEN
            blocks := blocks || 'the person left an agency'::text;
        END IF;
        IF EXISTS (SELECT 1 FROM customers.arrivals WHERE workspace_id = account)
            OR EXISTS (SELECT 1 FROM properties.arrivals WHERE workspace_id = account) THEN
            blocks := blocks || 'the account received customers or properties from an agency'::text;
        END IF;
        IF request.asked_at > now() THEN
            blocks := blocks || 'the day of the request is in the future'::text;
        END IF;
        IF cardinality(blocks) > 0 THEN
            RAISE EXCEPTION 'nothing changed: %', array_to_string(blocks, '; ');
        END IF;

        UPDATE auth.invitations SET deleted_at = now(), updated_at = now()
         WHERE workspace_id = account AND accepted_at IS NULL AND deleted_at IS NULL;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done VALUES ('invitations cancelled', changed);

        WITH closed AS (
            UPDATE auth.members SET deleted_at = now(), updated_at = now()
             WHERE workspace_id = account AND deleted_at IS NULL RETURNING id
        ) SELECT coalesce(array_agg(id), '{}') INTO members FROM closed;
        -- After a restore nobody knows any more who else was in it: a withdrawal gives it back at least to the owner.
        SELECT members || coalesce(array_agg(id), '{}') INTO members FROM auth.members m
         WHERE workspace_id = account AND user_id = request.person AND id <> ALL (members);
        INSERT INTO done VALUES ('other people who lose the account', greatest(cardinality(members) - 1, 0));

        UPDATE auth.users SET deleted_at = now(), updated_at = now() WHERE id = request.person AND NOT was_closed;
        UPDATE auth.sessions SET ended_at = now() WHERE user_id = request.person AND ended_at IS NULL;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done VALUES ('sessions ended', changed);

        WITH closed AS (
            UPDATE customers.lead_forms SET is_active = false, version = version + 1, updated_at = now()
             WHERE workspace_id = account AND is_active RETURNING id
        ) SELECT coalesce(array_agg(id), '{}') INTO forms FROM closed;
        INSERT INTO done VALUES ('forms turned off', cardinality(forms));

        INSERT INTO done SELECT 'accounts of others the person takes part in, left as they are', count(*)
          FROM auth.members WHERE user_id = request.person AND workspace_id IS DISTINCT FROM account AND deleted_at IS NULL;
        INSERT INTO auth.account_closures (id, workspace_id, user_id, asked_at, erase_from, member_ids, form_ids)
        VALUES (gen_random_uuid(), account, request.person, request.asked_at,
                request.asked_at + interval '30 days', members, forms);

    ELSIF request.step = 'reopen' THEN
        SELECT * INTO closure FROM auth.account_closures
         WHERE user_id = request.person AND withdrawn_at IS NULL AND erased_at IS NULL FOR UPDATE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'nothing changed: this person has no account waiting to be erased';
        END IF;
        IF EXISTS (SELECT 1 FROM auth.users WHERE id = request.person AND email_normalized = 'removida@example.invalid') THEN
            RAISE EXCEPTION 'nothing changed: this person was already erased';
        END IF;
        IF EXISTS (SELECT 1 FROM auth.users gone JOIN auth.users other ON other.id <> gone.id AND other.deleted_at IS NULL
             WHERE gone.id = request.person
               AND ((other.email_verified_at IS NOT NULL AND other.email_normalized = gone.email_normalized)
                 OR (other.phone_verified_at IS NOT NULL AND other.phone = gone.phone))) THEN
            RAISE EXCEPTION 'nothing changed: the e-mail or the phone is already confirmed in another sign-up';
        END IF;

        UPDATE auth.users SET deleted_at = NULL, updated_at = now() WHERE id = request.person;
        UPDATE auth.members SET deleted_at = NULL, updated_at = now()
         WHERE workspace_id = closure.workspace_id AND id = ANY (closure.member_ids);
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done VALUES ('people with the account again', changed);
        UPDATE customers.lead_forms SET is_active = true, version = version + 1, updated_at = now()
         WHERE workspace_id = closure.workspace_id AND id = ANY (closure.form_ids) AND NOT is_active;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done VALUES ('forms turned on', changed);
        UPDATE auth.account_closures SET withdrawn_at = now() WHERE id = closure.id;

    ELSIF request.step = 'erase' THEN
        -- Also one already erased: a restore brings the data back, and without it nothing is left to change.
        SELECT * INTO closure FROM auth.account_closures
         WHERE user_id = request.person AND withdrawn_at IS NULL FOR UPDATE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'nothing changed: this person has no account waiting to be erased';
        END IF;
        account := closure.workspace_id;
        PERFORM 1 FROM auth.users WHERE id = request.person AND deleted_at IS NOT NULL FOR UPDATE;
        IF NOT FOUND THEN
            blocks := blocks || 'the login is open'::text;
        END IF;
        SELECT suspended_at IS NOT NULL INTO is_suspended FROM auth.workspaces WHERE id = account FOR UPDATE;
        IF is_suspended THEN
            blocks := blocks || 'the account is suspended'::text;
        END IF;
        -- Again: they may have entered the team since, or a restore brought them back to it.
        IF EXISTS (SELECT 1 FROM auth.platform_members WHERE user_id = request.person AND removed_at IS NULL) THEN
            blocks := blocks || 'the person is in our team'::text;
        END IF;
        -- After a restore the table may have an earlier request, withdrawn since.
        IF greatest(closure.asked_at, request.asked_at) + interval '30 days' > now() THEN
            blocks := blocks || format('the wait ends on %s', greatest(closure.asked_at, request.asked_at) + interval '30 days');
        END IF;
        IF EXISTS (SELECT 1 FROM kernel.outbox WHERE workspace_id = account AND processed_at IS NULL) THEN
            blocks := blocks || 'an event of the account was not delivered yet'::text;
        END IF;
        IF EXISTS (SELECT 1 FROM customers.erasure_requests WHERE workspace_id = account AND status = 'open') THEN
            blocks := blocks || 'a customer has an open request to be erased'::text;
        END IF;
        -- The same five years as in retention.rs, from the last closing, also of a deal reopened since.
        IF EXISTS (
            SELECT 1 FROM (
                SELECT closed_on AS day FROM customers.deals WHERE workspace_id = account
                UNION ALL SELECT (occurred_at AT TIME ZONE 'America/Sao_Paulo')::date FROM customers.activities
                 WHERE workspace_id = account AND kind = 'deal_closed' AND deleted_at IS NULL
                UNION ALL SELECT (recorded_at AT TIME ZONE 'America/Sao_Paulo')::date FROM customers.closing_owners
                 WHERE workspace_id = account
            ) closings WHERE day > (now() AT TIME ZONE 'America/Sao_Paulo')::date - interval '5 years') THEN
            blocks := blocks || 'a deal closed less than 5 years ago'::text;
        END IF;
        IF EXISTS (SELECT 1 FROM properties.rentals WHERE workspace_id = account
             AND (ended_on IS NULL OR ended_on > (now() AT TIME ZONE 'America/Sao_Paulo')::date - interval '5 years')) THEN
            blocks := blocks || 'a rental is in force or ended less than 5 years ago'::text;
        END IF;
        -- Only the API has the key of the hash that keeps an address from everybody else.
        IF EXISTS (SELECT 1 FROM sites.sites WHERE workspace_id = account)
            OR EXISTS (SELECT 1 FROM sites.addresses WHERE workspace_id = account)
            OR EXISTS (SELECT 1 FROM sites.templates WHERE workspace_id = account) THEN
            blocks := blocks || 'the account has a site: run erase-site first, as erase-account.md says'::text;
        END IF;
        IF cardinality(blocks) > 0 THEN
            RAISE EXCEPTION 'nothing changed: %', array_to_string(blocks, '; ');
        END IF;

        SELECT coalesce(array_agg(id), '{}') INTO mine FROM auth.members WHERE user_id = request.person;

        FOREACH target IN ARRAY of_account LOOP
            EXECUTE format('DELETE FROM %s WHERE workspace_id = $1', target::regclass) USING account;
            GET DIAGNOSTICS changed = ROW_COUNT;
            INSERT INTO done SELECT target, changed WHERE changed > 0;
        END LOOP;
        -- What others offered to it: an offer to chosen accounts goes on with the others, or seen by nobody.
        FOREACH target IN ARRAY ARRAY['properties.catalogue_audiences', 'properties.catalogue_accesses'] LOOP
            EXECUTE format('DELETE FROM %s WHERE reader_workspace_id = $1', target::regclass) USING account;
            GET DIAGNOSTICS changed = ROW_COUNT;
            INSERT INTO done SELECT target || ' of other accounts', changed WHERE changed > 0;
        END LOOP;
        -- The requests for an address: the ones to the account go whole. The ones that it made are of the other account,
        -- which goes on knowing to whom it gave the address of an owner, and when it was opened.
        DELETE FROM catalogue.address_openings o USING catalogue.address_requests r
         WHERE r.id = o.request_id AND r.captor_workspace_id = account;
        DELETE FROM catalogue.address_requests WHERE captor_workspace_id = account;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done SELECT 'catalogue.address_requests', changed WHERE changed > 0;
        UPDATE catalogue.address_openings o SET opened_by_member_id = NULL FROM catalogue.address_requests r
         WHERE r.id = o.request_id AND r.asker_workspace_id = account;
        UPDATE catalogue.address_requests
           SET asker_workspace_id = NULL, asked_by_member_id = NULL, asker_whatsapp = NULL, version = version + 1,
               ended_at = CASE WHEN status IN ('open', 'released') THEN now() ELSE ended_at END,
               end_cause = CASE WHEN status IN ('open', 'released') THEN 'account_erased' ELSE end_cause END,
               status = CASE status WHEN 'open' THEN 'cancelled' WHEN 'released' THEN 'ended' ELSE status END
         WHERE asker_workspace_id = account;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done SELECT 'requests for an address that stay with the other account, emptied', changed WHERE changed > 0;
        -- The queue first: a delivery would write the record again.
        FOREACH target IN ARRAY ARRAY['kernel.outbox', 'audit.records'] LOOP
            EXECUTE format('DELETE FROM %s WHERE workspace_id = $1', target::regclass) USING account;
            GET DIAGNOSTICS changed = ROW_COUNT;
            INSERT INTO done SELECT target, changed WHERE changed > 0;
        END LOOP;
        -- The cost stays, so that the ceiling of the month does not change.
        UPDATE assistant.model_calls SET user_id = NULL
         WHERE user_id IS NOT NULL AND (workspace_id = account OR user_id = request.person);
        -- The cleanup finds the files of customers by this row, the ones of properties by properties.code_counters
        -- and the ones of the profile by auth.workspaces.
        INSERT INTO customers.erased_accounts (workspace_id) SELECT account WHERE account IS NOT NULL ON CONFLICT DO NOTHING;

        -- Sent by others while they had this account open: they are theirs, still in use, and the cleanup keeps them.
        INSERT INTO done SELECT 'profile files of other people in the folder, which stay',
               count(*) FILTER (WHERE photo_workspace_id = account) + count(*) FILTER (WHERE creci_card_workspace_id = account)
          FROM auth.broker_profiles WHERE user_id <> request.person HAVING account IS NOT NULL;

        -- In the accounts of others: what the person recorded stays, with ids and no name. The chat was only theirs.
        DELETE FROM assistant.conversations WHERE member_id = ANY (mine);
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done SELECT 'conversations of the person in accounts of others', changed WHERE changed > 0;
        DELETE FROM assistant.person_acceptances WHERE member_id = ANY (mine);
        DELETE FROM assistant.personal_book_choices WHERE member_id = ANY (mine);
        DELETE FROM dashboards.dashboards WHERE member_id = ANY (mine);
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done SELECT 'dashboards of the person in accounts of others', changed WHERE changed > 0;
        UPDATE auth.members SET deleted_at = now(), updated_at = now()
         WHERE user_id = request.person AND deleted_at IS NULL;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done SELECT 'accounts of others the person leaves', changed WHERE changed > 0;
        UPDATE auth.invitations SET deleted_at = now(), updated_at = now()
         WHERE invited_by = request.person AND accepted_at IS NULL AND deleted_at IS NULL;
        -- One sent to the same address afterwards may be for who signed up with it since.
        UPDATE auth.invitations i SET email = 'removida@example.invalid', email_normalized = 'removida@example.invalid',
               deleted_at = CASE WHEN i.accepted_at IS NULL THEN coalesce(i.deleted_at, now()) ELSE i.deleted_at END,
               updated_at = now()
          FROM (SELECT email_normalized AS address, deleted_at AS until FROM auth.users WHERE id = request.person
                UNION SELECT lower(email), replaced_at FROM auth.previous_emails WHERE user_id = request.person) used
         WHERE (i.email_normalized = used.address OR lower(i.email) = used.address) AND i.created_at <= used.until
           AND i.email_normalized <> 'removida@example.invalid';
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done SELECT 'invitations to the person, emptied', changed WHERE changed > 0;
        -- A withdrawal of somebody else gives nothing back to who was erased.
        UPDATE auth.account_closures c
           SET member_ids = ARRAY(SELECT id FROM unnest(c.member_ids) id WHERE id <> ALL (mine))
         WHERE c.user_id <> request.person AND c.withdrawn_at IS NULL AND c.erased_at IS NULL AND c.member_ids && mine;

        DELETE FROM auth.push_devices WHERE session_id IN (SELECT id FROM auth.sessions WHERE user_id = request.person);
        DELETE FROM auth.refresh_tokens WHERE session_id IN (SELECT id FROM auth.sessions WHERE user_id = request.person);
        FOREACH target IN ARRAY of_person LOOP
            EXECUTE format('DELETE FROM %s WHERE user_id = $1', target::regclass) USING request.person;
            GET DIAGNOSTICS changed = ROW_COUNT;
            INSERT INTO done SELECT target, changed WHERE changed > 0;
        END LOOP;
        -- Emptied and not deleted: the records of others point to them. The document, the e-mail and the phone are free.
        UPDATE auth.workspaces SET name = 'Conta removida', holder_document = '', updated_at = now(),
               deleted_at = coalesce(deleted_at, now())
         WHERE id = account AND (deleted_at IS NULL OR holder_document <> '');
        UPDATE auth.users SET name = 'Pessoa removida', email = 'removida@example.invalid',
               email_normalized = 'removida@example.invalid', phone = '', password_hash = '',
               email_verified_at = NULL, phone_verified_at = NULL, terms_version = NULL, terms_accepted_at = NULL,
               marketing_consent_version = NULL, marketing_consented_at = NULL, marketing_revoked_at = NULL,
               updated_at = now()
         WHERE id = request.person AND email_normalized <> 'removida@example.invalid';
        UPDATE auth.account_closures SET erased_at = now() WHERE id = closure.id AND erased_at IS NULL;

    ELSE
        RAISE EXCEPTION 'nothing changed: the step is close, reopen or erase';
    END IF;
END $$;

SELECT what, how_many FROM done;
SELECT c.workspace_id AS account, c.user_id AS person, c.asked_at, c.erase_from, c.withdrawn_at, c.erased_at
  FROM auth.account_closures c JOIN asked ON asked.person = c.user_id ORDER BY c.asked_at DESC LIMIT 1;
COMMIT;
