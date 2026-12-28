-- Used only by restore-after-changes.md. Runs in the database just restored; the previous one is imobflix_before.
-- One transaction: if anything fails, nothing is applied. Checked by backend/app/src/tests/restore.rs.
SET client_min_messages = warning;
BEGIN;

CREATE EXTENSION postgres_fdw;
CREATE SERVER was FOREIGN DATA WRAPPER postgres_fdw OPTIONS (dbname 'imobflix_before');
-- Without a user, postgres_fdw connects as the one of the operating system, which may not exist here.
DO $$ BEGIN
    EXECUTE format('CREATE USER MAPPING FOR CURRENT_USER SERVER was OPTIONS (user %L)', current_user);
END $$;
CREATE SCHEMA was_auth;
CREATE SCHEMA was_audit;
CREATE SCHEMA was_customers;
CREATE SCHEMA was_finance;
CREATE SCHEMA was_kernel;
-- A generated column may use a function that the version restored does not have. Here it is only read.
IMPORT FOREIGN SCHEMA auth FROM SERVER was INTO was_auth OPTIONS (import_generated 'false');
IMPORT FOREIGN SCHEMA audit FROM SERVER was INTO was_audit OPTIONS (import_generated 'false');
IMPORT FOREIGN SCHEMA customers FROM SERVER was INTO was_customers OPTIONS (import_generated 'false');
IMPORT FOREIGN SCHEMA finance FROM SERVER was INTO was_finance OPTIONS (import_generated 'false');
IMPORT FOREIGN SCHEMA kernel FROM SERVER was INTO was_kernel OPTIONS (import_generated 'false');
-- The chat, the dashboards, the properties, the sites and the catalogue, only when both versions have them. The generated columns are computed here again.
CREATE SCHEMA was_assistant;
CREATE SCHEMA was_dashboards;
CREATE SCHEMA was_properties;
CREATE SCHEMA was_sites;
CREATE SCHEMA was_catalogue;
CREATE FOREIGN TABLE was_kernel.schemas (nspname name) SERVER was OPTIONS (schema_name 'pg_catalog', table_name 'pg_namespace');
DO $$ DECLARE
    module text;
BEGIN
    FOREACH module IN ARRAY ARRAY['assistant', 'dashboards', 'properties', 'sites', 'catalogue'] LOOP
        IF to_regnamespace(module) IS NOT NULL AND EXISTS (SELECT 1 FROM was_kernel.schemas s WHERE s.nspname = module) THEN
            EXECUTE format('IMPORT FOREIGN SCHEMA %I FROM SERVER was INTO %I OPTIONS (import_generated ''false'')', module, 'was_' || module);
        END IF;
    END LOOP;
END $$;
-- One package may have 600 kB, and 100 rows at a time took more than 200 MB.
ALTER FOREIGN TABLE IF EXISTS was_properties.departure_packages OPTIONS (ADD fetch_size '5');

-- Without the lists, nobody could say any more what each broker who left takes with them.
DO $$ BEGIN
    IF to_regclass('customers.departures') IS NULL AND EXISTS (SELECT 1 FROM was_customers.departures) THEN
        RAISE EXCEPTION 'someone already left an agency: restore a version that has customers.departures';
    END IF;
    -- The account would open again without anybody deciding it.
    IF EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'was_auth.workspaces'::regclass AND attname = 'suspended_at')
        AND NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'auth.workspaces'::regclass AND attname = 'suspended_at') THEN
        IF EXISTS (SELECT 1 FROM was_auth.workspaces WHERE suspended_at IS NOT NULL) THEN
            RAISE EXCEPTION 'an account is suspended: restore a version that has auth.workspaces.suspended_at';
        END IF;
    END IF;
    -- What our team took off the air would come back when the site is on that version again.
    IF to_regclass('auth.creci_checks') IS NULL AND to_regclass('was_auth.creci_checks') IS NOT NULL THEN
        -- Also who changed one of the checked data since the approval, which no column says.
        IF EXISTS (SELECT 1 FROM was_auth.creci_checks c LEFT JOIN was_auth.broker_profiles p ON p.user_id = c.user_id
                    WHERE c.barred_at IS NOT NULL OR (c.decision = 'approved' AND
                          (c.full_name, c.professional_name, c.document_type, c.document, c.creci_number, c.creci_state, c.creci_type)
                          IS DISTINCT FROM (p.full_name, p.professional_name, p.document_type, p.document, p.creci_number, p.creci_state, p.creci_type))) THEN
            RAISE EXCEPTION 'a CRECI is barred: restore a version that has auth.creci_checks';
        END IF;
    END IF;
    -- The other way around: what this script copies would erase them, and nobody would know who was barred.
    IF to_regclass('auth.creci_checks') IS NOT NULL AND to_regclass('was_auth.creci_checks') IS NULL THEN
        IF EXISTS (SELECT 1 FROM auth.creci_checks) THEN
            RAISE EXCEPTION 'the backup has CRECI checks and the current database has no place for them';
        END IF;
    END IF;
    IF to_regclass('properties.rental_months') IS NULL AND to_regclass('was_properties.rental_months') IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM was_properties.rental_months) THEN
            RAISE EXCEPTION 'payments of rentals were recorded: restore a version that has properties.rental_months';
        END IF;
    END IF;
    IF to_regclass('properties.properties') IS NOT NULL AND to_regclass('was_properties.properties') IS NOT NULL
        AND EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('was_properties.properties') AND attname = 'belongs_to')
        AND NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('properties.properties') AND attname = 'belongs_to') THEN
        IF EXISTS (SELECT 1 FROM was_properties.properties WHERE belongs_to IS NOT NULL) THEN
            RAISE EXCEPTION 'an agency has properties: restore a version that has properties.properties.belongs_to';
        END IF;
    END IF;
    -- Without the mark, the agency would read again what the broker took.
    IF to_regclass('properties.properties') IS NOT NULL AND to_regclass('was_properties.properties') IS NOT NULL
        AND EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('was_properties.properties') AND attname = 'leaving_since')
        AND NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('properties.properties') AND attname = 'leaving_since') THEN
        IF EXISTS (SELECT 1 FROM was_properties.properties WHERE leaving_since IS NOT NULL) THEN
            RAISE EXCEPTION 'a property left an agency with its broker: restore a version that has properties.properties.leaving_since';
        END IF;
    END IF;
    -- Each copy may be the only one.
    IF to_regclass('properties.departure_packages') IS NULL AND to_regclass('was_properties.departure_packages') IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM was_properties.departure_packages) THEN
            RAISE EXCEPTION 'properties were copied for a broker who left: restore a version that has properties.departure_packages';
        END IF;
    END IF;
    IF to_regclass('properties.arrivals') IS NULL AND to_regclass('was_properties.arrivals') IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM was_properties.arrivals) THEN
            RAISE EXCEPTION 'a property arrived with its broker: restore a version that has properties.arrivals';
        END IF;
    END IF;
    IF to_regclass('customers.departure_packages') IS NULL AND to_regclass('was_customers.departure_packages') IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM was_customers.departure_packages) THEN
            RAISE EXCEPTION 'customers wait for a broker who left: restore a version that has customers.departure_packages';
        END IF;
    END IF;
    -- Answered or not: without the row, the customer comes back and nobody knows that they asked to be erased.
    IF to_regclass('customers.departure_requests') IS NULL AND to_regclass('was_customers.departure_requests') IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM was_customers.departure_requests WHERE kind = 'erasure') THEN
            RAISE EXCEPTION 'a customer who left asked to be erased: restore a version that has customers.departure_requests';
        END IF;
    END IF;
    IF to_regclass('customers.broker_requests') IS NULL AND to_regclass('was_customers.broker_requests') IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM was_customers.broker_requests WHERE kind = 'erasure') THEN
            RAISE EXCEPTION 'who left passed on a request to erase a customer: restore a version that has customers.broker_requests';
        END IF;
    END IF;
END $$;
-- Somebody else could choose an address that is already on cards and in links, also one of an account that was erased.
DO $$ DECLARE
    has_address boolean;
BEGIN
    IF to_regnamespace('sites') IS NULL AND EXISTS (SELECT 1 FROM was_kernel.schemas WHERE nspname = 'sites') THEN
        IMPORT FOREIGN SCHEMA sites FROM SERVER was INTO was_sites;
        IF to_regclass('was_sites.addresses') IS NOT NULL THEN
            EXECUTE 'SELECT EXISTS (SELECT 1 FROM was_sites.addresses) OR EXISTS (SELECT 1 FROM was_sites.retired_addresses)' INTO has_address;
            IF has_address THEN
                RAISE EXCEPTION 'a broker has the address of a site: restore a version that has sites.addresses';
            END IF;
        END IF;
    END IF;
END $$;
-- The same for what a table says in a column that the version of the backup does not have: it would be lost in silence.
DO $$ DECLARE
    wanted record;
    is_filled boolean;
BEGIN
    FOR wanted IN SELECT * FROM (VALUES
        ('erasure_requests', 'departed_at'), ('erasure_requests', 'agreed_at'),
        ('departure_contacts', 'original_erased_at'), ('departure_contacts', 'document_hash')) v (name, col)
    LOOP
        CONTINUE WHEN to_regclass('customers.' || wanted.name) IS NULL
            OR EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('customers.' || wanted.name) AND attname = wanted.col)
            OR NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('was_customers.' || wanted.name) AND attname = wanted.col);
        EXECUTE format('SELECT EXISTS (SELECT 1 FROM was_customers.%I WHERE %I IS NOT NULL)', wanted.name, wanted.col) INTO is_filled;
        IF is_filled THEN
            RAISE EXCEPTION 'something about who left would be lost: restore a version that has customers.%.%', wanted.name, wanted.col;
        END IF;
    END LOOP;
END $$;

-- Copies every column of the rows that exist on both sides, except the ones listed.
CREATE PROCEDURE pg_temp.copy_rows(target regclass, except_columns text[], condition text DEFAULT 'true', key text DEFAULT 'id')
LANGUAGE plpgsql AS $$
DECLARE
    names text;
BEGIN
    SELECT string_agg(format('%1$I = w.%1$I', attname), ', ') INTO names
      FROM pg_attribute
     WHERE attrelid = target AND attnum > 0 AND NOT attisdropped AND attgenerated = '' AND attname <> key
       AND attname <> ALL (except_columns);
    EXECUTE format('UPDATE %s t SET %s FROM was_%s w WHERE w.%I = t.%I AND (%s)', target, names, target, key, key, condition);
END $$;

-- Empties what was emptied since the backup. A value that was corrected keeps the one of the backup.
CREATE PROCEDURE pg_temp.keep_empty(target regclass, columns text[], key text DEFAULT 'id')
LANGUAGE plpgsql AS $$
DECLARE
    names text;
BEGIN
    SELECT string_agg(format('%1$I = CASE WHEN w.%1$I IS NULL THEN NULL ELSE t.%1$I END', name), ', ') INTO names
      FROM unnest(columns) name JOIN pg_attribute ON attrelid = target AND attname = name AND NOT attisdropped;
    EXECUTE format('UPDATE %s t SET %s FROM was_%s w WHERE w.%I = t.%I', target, names, target, key, key);
END $$;

-- Leaves in the table only the rows of the current database, in the columns that both versions have. With `adds`,
-- the rows of the backup stay too.
CREATE PROCEDURE pg_temp.replace_rows(target text, condition text DEFAULT 'true', adds boolean DEFAULT false)
LANGUAGE plpgsql AS $$
DECLARE
    names text;
BEGIN
    IF to_regclass(target) IS NULL THEN
        RETURN;
    END IF;
    IF NOT adds THEN
        EXECUTE format('DELETE FROM %s', target);
    END IF;
    IF to_regclass('was_' || target) IS NULL THEN
        RETURN;
    END IF;
    SELECT string_agg(quote_ident(t.attname), ', ' ORDER BY t.attnum) INTO names
      FROM pg_attribute t JOIN pg_attribute s ON s.attname = t.attname AND s.attrelid = ('was_' || target)::regclass
     WHERE t.attrelid = target::regclass AND t.attnum > 0 AND NOT t.attisdropped AND t.attgenerated = ''
       AND s.attnum > 0 AND NOT s.attisdropped;
    EXECUTE format('INSERT INTO %1$s (%2$s) SELECT %2$s FROM was_%1$s w WHERE %3$s %4$s', target, names, condition,
        CASE WHEN adds THEN 'ON CONFLICT DO NOTHING' ELSE '' END);
END $$;

-- Answers with the rows of the backup where the current database would answer: what the script copies stays as it was.
CREATE PROCEDURE pg_temp.keep_backup(target text, condition text)
LANGUAGE plpgsql AS $$
DECLARE
    names text;
    then_name text := split_part(target, '.', 2) || '_then';
BEGIN
    EXECUTE format('ALTER FOREIGN TABLE was_%s RENAME TO %I', target, then_name);
    EXECUTE format('CREATE TABLE was_%s AS SELECT * FROM was_%I.%I', target, split_part(target, '.', 1), then_name);
    SELECT string_agg(quote_ident(t.attname), ', ') INTO names
      FROM pg_attribute t JOIN pg_attribute s ON s.attname = t.attname AND s.attrelid = ('was_' || target)::regclass
     WHERE t.attrelid = target::regclass AND t.attnum > 0 AND NOT t.attisdropped AND t.attgenerated = ''
       AND s.attnum > 0 AND NOT s.attisdropped;
    EXECUTE format('DELETE FROM was_%s w WHERE %s', target, condition);
    EXECUTE format('INSERT INTO was_%1$s (%2$s) SELECT %2$s FROM %1$s w WHERE %3$s', target, names, condition);
END $$;

-- Who arrived after the backup and whose copy the agency erased by the term: what waits for the broker comes from
-- the package of the backup, or else from the original there. With neither, or when they or somebody of their deals
-- asked to be erased since, a person decides. Whose own request nobody answered yet only has the package, to be asked again. Who was erased or removed in the individual account is not here.
CREATE TEMP TABLE by_the_term (departure_id uuid, contact_id uuid, comes_from text) ON COMMIT DROP;
CREATE TEMP TABLE files_again (id uuid) ON COMMIT DROP;
DO $$ BEGIN
    IF to_regclass('customers.arrivals') IS NULL OR to_regclass('was_customers.broker_requests') IS NULL
       OR NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = to_regclass('was_customers.departure_contacts') AND attname = 'original_erased_at') THEN
        RETURN;
    END IF;
    CREATE TEMP TABLE people_of_deals ON COMMIT DROP AS
    SELECT p.deal_id, coalesce(c.merged_into_id, c.id) AS contact_id
      FROM (SELECT deal_id, contact_id FROM was_customers.deal_parties
            UNION SELECT deal_id, contact_id FROM was_customers.activities WHERE kind = 'party_removed') p
      JOIN was_customers.contacts c ON c.id = p.contact_id;
    CREATE TEMP TABLE asked_to_be_erased ON COMMIT DROP AS
    SELECT contact_id, answer IS NULL OR answer = 'contested' AS may_wait FROM was_customers.departure_requests
     WHERE kind = 'erasure' AND (answer IN ('done', 'expired') OR copy_erased_at IS NOT NULL)
    UNION SELECT contact_id, false FROM was_customers.broker_requests WHERE kind = 'erasure'
    UNION SELECT contact_id, false FROM was_customers.departure_packages WHERE erased_at IS NOT NULL
    -- By the agency itself.
    UNION SELECT coalesce(w.merged_into_id, w.id), false FROM was_customers.contacts w JOIN customers.contacts b ON b.id = w.id
     WHERE w.anonymized_at IS NOT NULL AND b.anonymized_at IS NULL AND NOT EXISTS (
           SELECT 1 FROM was_customers.departure_contacts l
            WHERE l.contact_id = coalesce(w.merged_into_id, w.id) AND l.original_erased_at IS NOT NULL);
    INSERT INTO by_the_term
    SELECT l.departure_id, l.contact_id, CASE
           WHEN l.contact_id IN (SELECT contact_id FROM asked_to_be_erased WHERE NOT may_wait) OR EXISTS (
                SELECT 1 FROM people_of_deals mine JOIN people_of_deals other ON other.deal_id = mine.deal_id
                  JOIN asked_to_be_erased asked ON asked.contact_id = other.contact_id
                 WHERE mine.contact_id = l.contact_id AND other.contact_id <> l.contact_id) THEN 'nowhere'
           WHEN EXISTS (SELECT 1 FROM customers.departure_packages k WHERE k.id = p.id AND k.content IS NOT NULL) THEN 'package'
           WHEN l.contact_id IN (SELECT contact_id FROM asked_to_be_erased) THEN 'nowhere'
           WHEN EXISTS (
                SELECT 1 FROM customers.departure_contacts b JOIN customers.contacts c ON c.id = b.contact_id
                 WHERE b.departure_id = l.departure_id AND b.contact_id = l.contact_id
                   AND b.left_at IS NOT NULL AND c.anonymized_at IS NULL) THEN 'original'
           ELSE 'nowhere' END
      FROM was_customers.departure_contacts l
      JOIN was_customers.departure_packages p ON p.departure_id = l.departure_id AND p.contact_id = l.contact_id
      JOIN was_customers.arrivals w ON w.package_id = p.id
      JOIN was_customers.contacts there ON there.id = w.contact_id
      JOIN was_customers.contacts kept ON kept.id = coalesce(there.merged_into_id, there.id)
     WHERE l.original_erased_at IS NOT NULL AND kept.anonymized_at IS NULL AND kept.deleted_at IS NULL
       AND NOT EXISTS (SELECT 1 FROM customers.arrivals a WHERE a.package_id = p.id);

    CREATE TEMP TABLE packages_again ON COMMIT DROP AS
    SELECT k.* FROM customers.departure_packages k JOIN by_the_term t USING (departure_id, contact_id) WHERE t.comes_from = 'package';
    CREATE TEMP TABLE package_files_again ON COMMIT DROP AS
    SELECT f.* FROM customers.departure_package_files f JOIN packages_again k ON k.id = f.package_id;
    CREATE TEMP TABLE package_fields_again ON COMMIT DROP AS
    SELECT f.* FROM customers.departure_package_fields f JOIN packages_again k ON k.id = f.package_id;
    CREATE TEMP TABLE package_deals_again ON COMMIT DROP AS
    SELECT d.* FROM customers.departure_package_deals d WHERE d.content IS NOT NULL AND EXISTS (
        SELECT 1 FROM packages_again k JOIN people_of_deals p ON p.contact_id = k.contact_id
         WHERE k.departure_id = d.departure_id AND p.deal_id = d.deal_id);
    INSERT INTO files_again SELECT id FROM package_files_again WHERE storage_key IS NOT NULL;

    IF EXISTS (SELECT 1 FROM by_the_term WHERE comes_from = 'original') THEN
        CREATE TEMP TABLE contacts_again ON COMMIT DROP AS
        SELECT c.id FROM customers.contacts c JOIN by_the_term t ON t.contact_id = coalesce(c.merged_into_id, c.id)
         WHERE t.comes_from = 'original';
        CREATE TEMP TABLE deals_again ON COMMIT DROP AS
        SELECT d.id FROM customers.deals d WHERE d.transferred_at IS NOT NULL
           AND d.id IN (SELECT deal_id FROM customers.deal_parties WHERE contact_id IN (SELECT id FROM contacts_again));
        CREATE TEMP TABLE leads_again ON COMMIT DROP AS
        SELECT id FROM customers.leads WHERE contact_id IN (SELECT id FROM contacts_again);
        INSERT INTO files_again
        SELECT f.document_id FROM customers.departure_files f JOIN customers.contact_documents d ON d.id = f.document_id
         WHERE f.contact_id IN (SELECT id FROM contacts_again) AND d.deleted_at IS NULL;
        CALL pg_temp.keep_backup('customers.contacts', 'w.id IN (SELECT id FROM contacts_again)');
        CALL pg_temp.keep_backup('customers.contact_data_facts', 'w.contact_id IN (SELECT id FROM contacts_again)');
        CALL pg_temp.keep_backup('customers.leads', 'w.id IN (SELECT id FROM leads_again)');
        CALL pg_temp.keep_backup('customers.lead_submissions', 'w.lead_id IN (SELECT id FROM leads_again)');
        CALL pg_temp.keep_backup('customers.follow_ups', 'w.contact_id IN (SELECT id FROM contacts_again)');
        CALL pg_temp.keep_backup('customers.deals', 'w.id IN (SELECT id FROM deals_again)');
        CALL pg_temp.keep_backup('customers.deal_checklist_items', 'w.deal_id IN (SELECT id FROM deals_again)');
        CALL pg_temp.keep_backup('customers.activities',
            'w.contact_id IN (SELECT id FROM contacts_again) OR (w.contact_id IS NULL AND w.deal_id IN (SELECT id FROM deals_again))');
        CALL pg_temp.keep_backup('customers.contact_documents',
            'w.contact_id IN (SELECT id FROM contacts_again) OR (w.contact_id IS NULL AND w.deal_id IN (SELECT id FROM deals_again))');
        CALL pg_temp.keep_backup('customers.departure_contacts', 'w.contact_id IN (SELECT id FROM contacts_again)');
        CALL pg_temp.keep_backup('customers.departure_fields', 'w.contact_id IN (SELECT id FROM contacts_again)');
        CALL pg_temp.keep_backup('customers.departure_files', 'w.contact_id IN (SELECT id FROM contacts_again)');
    END IF;
END $$;

CREATE TEMP TABLE edited_contacts ON COMMIT DROP AS
SELECT t.id FROM customers.contacts t JOIN was_customers.contacts w ON w.id = t.id
 WHERE w.version <> t.version AND w.deleted_at IS NULL AND w.transferred_at IS NULL;

-- People: e-mail, phone, password, consent and removal as they were. Bank data and Pix key too.
-- The first update frees the unique indexes, so that the order of the rows does not matter.
UPDATE auth.users SET email_verified_at = NULL, phone_verified_at = NULL;
CALL pg_temp.copy_rows('auth.users', '{}');
CALL pg_temp.copy_rows('auth.broker_profiles',
    '{photo_workspace_id,photo_key,creci_card_workspace_id,creci_card_key}', 'true', 'user_id');
DELETE FROM auth.two_factors;
INSERT INTO auth.two_factors SELECT w.* FROM was_auth.two_factors w JOIN auth.users u ON u.id = w.user_id;
INSERT INTO auth.recovery_codes SELECT w.* FROM was_auth.recovery_codes w JOIN auth.two_factors t ON t.id = w.two_factor_id;
-- A version from before "Baixar meus dados" or the morning e-mail refuses its events, so there they are left behind.
INSERT INTO auth.person_events
SELECT w.* FROM was_auth.person_events w JOIN auth.users u ON u.id = w.user_id
 WHERE (w.event <> 'data_downloaded' OR EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'auth.person_events'::regclass AND pg_get_constraintdef(oid) LIKE '%data_downloaded%'))
   AND (w.event NOT IN ('morning_email_turned_on', 'morning_email_turned_off') OR EXISTS (
    SELECT 1 FROM pg_constraint
     WHERE conrelid = 'auth.person_events'::regclass AND pg_get_constraintdef(oid) LIKE '%morning_email_turned_on%'))
    ON CONFLICT DO NOTHING;
-- Who wants the e-mail of the morning, and what already went today.
CALL pg_temp.replace_rows('auth.morning_emails', 'EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
-- The addresses that still hear about a copy of the data.
CALL pg_temp.replace_rows('auth.previous_emails', 'EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
-- Who is in our team, who looked at each case and card and what was decided: nobody comes back to the team, and nobody leaves a suspension.
CALL pg_temp.replace_rows('auth.platform_members', 'EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
CALL pg_temp.replace_rows('auth.platform_entries', 'EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
CALL pg_temp.replace_rows('auth.creci_checks', 'EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
CALL pg_temp.replace_rows('auth.creci_check_events', 'EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
CALL pg_temp.replace_rows('auth.creci_case_views', 'w.user_id IS NULL OR EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');

-- Nothing opened by a link, a code or a session of the backup works again.
DELETE FROM auth.password_recoveries;
DO $$ BEGIN
    IF to_regclass('auth.recovery_links') IS NOT NULL THEN
        DELETE FROM auth.recovery_links;
    END IF;
END $$;
DO $$ BEGIN
    IF to_regclass('auth.push_devices') IS NOT NULL THEN
        DELETE FROM auth.push_devices;
    END IF;
END $$;
DELETE FROM auth.contact_changes;
DELETE FROM auth.verification_codes;
UPDATE auth.sessions SET ended_at = now() WHERE ended_at IS NULL;

-- Team: roles, finance access, who left, invitations used or cancelled, deadline and acceptances.
UPDATE auth.members SET deleted_at = now() WHERE deleted_at IS NULL;
CALL pg_temp.copy_rows('auth.members', '{workspace_id,user_id,kind}');
UPDATE auth.invitations SET deleted_at = now() WHERE deleted_at IS NULL;
CALL pg_temp.copy_rows('auth.invitations', '{workspace_id,invited_by}');
-- Who closed their account since the backup goes on waiting, with the same day and what a withdrawal gives back.
CALL pg_temp.replace_rows('auth.account_closures');
-- The files of the whole account are in the storage, which stays as it is now.
CALL pg_temp.replace_rows('auth.account_exports', 'EXISTS (SELECT 1 FROM auth.workspaces a WHERE a.id = w.workspace_id) '
    'AND EXISTS (SELECT 1 FROM auth.users u WHERE u.id = w.user_id)');
UPDATE auth.workspaces t SET hold_days = w.hold_days, deleted_at = w.deleted_at FROM was_auth.workspaces w WHERE w.id = t.id;
-- An account suspended since the backup stays so, and one that opened again stays open.
DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'auth.workspaces'::regclass AND attname = 'suspended_at')
        AND EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'was_auth.workspaces'::regclass AND attname = 'suspended_at') THEN
        UPDATE auth.workspaces t SET suspended_at = w.suspended_at FROM was_auth.workspaces w WHERE w.id = t.id;
    END IF;
END $$;
-- An address that this number ended does not open again.
DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'auth.workspaces'::regclass AND attname = 'access_epoch')
        AND EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'was_auth.workspaces'::regclass AND attname = 'access_epoch') THEN
        UPDATE auth.workspaces t SET access_epoch = w.access_epoch FROM was_auth.workspaces w WHERE w.id = t.id;
    END IF;
END $$;
INSERT INTO auth.rule_acceptances
SELECT w.* FROM was_auth.rule_acceptances w JOIN auth.members m ON m.id = w.member_id ON CONFLICT DO NOTHING;
-- The proof of each acceptance of the terms, and nothing already told is told again. A version from before these tables has no place for them.
DO $$ BEGIN
    IF to_regclass('auth.terms_acceptances') IS NOT NULL AND to_regclass('was_auth.terms_acceptances') IS NOT NULL THEN
        INSERT INTO auth.terms_acceptances (user_id, version, accepted_at)
        SELECT w.user_id, w.version, w.accepted_at FROM was_auth.terms_acceptances w JOIN auth.users u ON u.id = w.user_id ON CONFLICT DO NOTHING;
    END IF;
    IF to_regclass('auth.terms_notices') IS NOT NULL AND to_regclass('was_auth.terms_notices') IS NOT NULL THEN
        INSERT INTO auth.terms_notices (user_id, version, seen_at)
        SELECT w.user_id, w.version, w.seen_at FROM was_auth.terms_notices w JOIN auth.users u ON u.id = w.user_id ON CONFLICT DO NOTHING;
        DELETE FROM auth.terms_emails;
        INSERT INTO auth.terms_emails (id, user_id, version, next_attempt_at, sent_at)
        SELECT w.id, w.user_id, w.version, w.next_attempt_at, w.sent_at FROM was_auth.terms_emails w JOIN auth.users u ON u.id = w.user_id;
    END IF;
END $$;
DELETE FROM finance.book_access t WHERE NOT EXISTS (
    SELECT 1 FROM was_finance.book_access w WHERE w.book_id = t.book_id AND w.member_id = t.member_id);

-- Forms, with every text already shown, so that a version never means two texts.
-- Only the columns the restored version has: one from before the notice and the policy has no place for them.
DO $$ DECLARE
    names text;
BEGIN
    SELECT string_agg(quote_ident(attname), ', ' ORDER BY attnum) INTO names FROM pg_attribute
     WHERE attrelid = 'customers.lead_form_consents'::regclass AND attnum > 0 AND NOT attisdropped;
    EXECUTE format('INSERT INTO customers.lead_form_consents (%s) SELECT %s FROM was_customers.lead_form_consents w '
        'WHERE EXISTS (SELECT 1 FROM customers.lead_forms f WHERE f.id = w.form_id) ON CONFLICT DO NOTHING', names, names);
END $$;
CALL pg_temp.copy_rows('customers.lead_forms', '{workspace_id}');

-- Customers: first the removed, the erased and the ones who left with a broker, which frees their document for another record.
CALL pg_temp.copy_rows('customers.contacts', '{workspace_id,merged_into_id}',
    'w.anonymized_at IS NOT NULL OR w.transferred_at IS NOT NULL OR (w.deleted_at IS NOT NULL AND w.merged_into_id IS NULL)');
CALL pg_temp.keep_empty('customers.contacts',
    '{email,rg,rg_issuer,birth_date,marital_status,profession,zip_code,street,street_number,complement,district,city,state,notes,source,external_reference}');

-- Then the document and who sees each one. A merge made after the backup is undone, so the record that
-- received it keeps its own document and does not inherit the person in charge of the other.
CREATE TEMP TABLE final_contacts ON COMMIT DROP AS
SELECT t.id, w.ownership, w.owner_member_id,
       CASE WHEN m.received AND t.assignee_member_id IS NULL THEN NULL ELSE w.assignee_member_id END AS assignee_member_id,
       CASE WHEN m.received AND w.document IS NOT NULL THEN t.document_type ELSE w.document_type END AS document_type,
       CASE WHEN m.received AND w.document IS NOT NULL THEN t.document ELSE w.document END AS document
  FROM customers.contacts t
  JOIN was_customers.contacts w ON w.id = t.id
 CROSS JOIN LATERAL (SELECT EXISTS (
       SELECT 1 FROM was_customers.contacts o JOIN customers.contacts r ON r.id = o.id
        WHERE o.merged_into_id = t.id AND r.merged_into_id IS NULL) AS received) m;
UPDATE customers.contacts SET document_type = NULL, document = NULL, assignee_member_id = NULL
 WHERE id IN (SELECT id FROM final_contacts);
UPDATE customers.contacts t
   SET ownership = f.ownership, owner_member_id = f.owner_member_id, assignee_member_id = f.assignee_member_id,
       document_type = f.document_type, document = f.document
  FROM final_contacts f WHERE f.id = t.id;

-- Who recorded the document goes with it, or the agency's correction would leave with the broker.
CREATE TEMP TABLE current_documents ON COMMIT DROP AS
SELECT f.id FROM final_contacts f JOIN was_customers.contacts w ON w.id = f.id
 WHERE f.document IS NOT DISTINCT FROM w.document AND w.merged_into_id IS NULL;
DELETE FROM customers.contact_data_facts WHERE block = 'document' AND contact_id IN (SELECT id FROM current_documents);
INSERT INTO customers.contact_data_facts
SELECT w.* FROM was_customers.contact_data_facts w JOIN current_documents c ON c.id = w.contact_id WHERE w.block = 'document';

-- What was removed or erased around them.
UPDATE customers.deals t SET deleted_at = w.deleted_at
  FROM was_customers.deals w WHERE w.id = t.id AND w.deleted_at IS NOT NULL;
-- The deals that left with a broker, after every other one so that no position repeats. A stage created
-- after the backup is not here: the deal keeps the one it had.
CALL pg_temp.copy_rows('customers.deals', '{workspace_id,stage_id,position,action_hash,action_content_hash,action_user_id}', 'w.transferred_at IS NOT NULL');
UPDATE customers.deals t SET stage_id = w.stage_id, position = w.place
  FROM (SELECT d.id, d.stage_id, (SELECT max(position) FROM customers.deals) + row_number() OVER (ORDER BY d.id) AS place
          FROM was_customers.deals d JOIN customers.stages s ON s.id = d.stage_id WHERE d.transferred_at IS NOT NULL) w
 WHERE w.id = t.id;
CALL pg_temp.keep_empty('customers.deals', '{description,contract_url,external_reference,unit_id}');
DELETE FROM customers.deal_parties t USING customers.contacts c
 WHERE c.id = t.contact_id AND c.deleted_at IS NOT NULL AND NOT EXISTS (
    SELECT 1 FROM was_customers.deal_parties w WHERE w.deal_id = t.deal_id AND w.contact_id = t.contact_id);
DELETE FROM customers.deal_assignees t USING was_customers.deals w WHERE w.id = t.deal_id;
INSERT INTO customers.deal_assignees
SELECT w.* FROM was_customers.deal_assignees w
  JOIN customers.deals d ON d.id = w.deal_id JOIN auth.users u ON u.id = w.user_id;
CALL pg_temp.copy_rows('customers.contact_documents', '{workspace_id,contact_id,deal_id}', 'w.deleted_at IS NOT NULL');
CALL pg_temp.copy_rows('customers.leads', '{workspace_id,contact_id,deal_id}',
    'w.deleted_at IS NOT NULL OR w.contact_id IN (SELECT id FROM was_customers.contacts WHERE anonymized_at IS NOT NULL)');
CALL pg_temp.copy_rows('customers.activities', '{workspace_id,contact_id,deal_id,action_id,action_user_id}',
    $$(w.body IS NULL OR w.deleted_at IS NOT NULL) AND w.kind <> 'proposal'$$);
-- Of a proposal, only the removal and the emptied text. The rest stays as in the backup: a state and an amount of
-- different days would make a proposal that never existed.
UPDATE customers.activities t SET body = CASE WHEN w.body IS NULL THEN NULL ELSE t.body END, deleted_at = w.deleted_at
  FROM was_customers.activities w
 WHERE w.id = t.id AND w.kind = 'proposal' AND (w.body IS NULL OR w.deleted_at IS NOT NULL);
-- What holds a deal at a departure. A version from before this table has no place for it.
DO $$ BEGIN
    IF to_regclass('customers.hold_facts') IS NOT NULL THEN
        DELETE FROM customers.hold_facts;
        INSERT INTO customers.hold_facts (id, workspace_id, deal_id, member_id, reason, activity_id, recorded_at, ended_at, ended_by_member_id)
        SELECT w.id, w.workspace_id, w.deal_id, w.member_id, w.reason, a.id, w.recorded_at, w.ended_at, w.ended_by_member_id
          FROM was_customers.hold_facts w JOIN customers.deals d ON d.id = w.deal_id
          LEFT JOIN customers.activities a ON a.id = w.activity_id;
    END IF;
END $$;
-- Who owned the property of a deal closed after the backup: their data is still kept for 5 years. A merge made after
-- the backup is undone, and nobody can tell which of the two records was the owner: both are kept, and are on the list.
-- A version from before this table has no place for it.
CREATE TEMP TABLE kept_owners (workspace_id uuid, deal_id uuid, closing_id uuid, contact_id uuid, recorded_at timestamptz, was_merged boolean) ON COMMIT DROP;
DO $$ BEGIN
    IF to_regclass('customers.closing_owners') IS NOT NULL AND to_regclass('was_customers.closing_owners') IS NOT NULL THEN
        INSERT INTO kept_owners
        WITH RECURSIVE undone AS (
            SELECT w.id AS merged_id, w.merged_into_id AS kept_id FROM was_customers.contacts w JOIN customers.contacts t ON t.id = w.id
             WHERE w.merged_into_id IS NOT NULL AND t.merged_into_id IS NULL
            UNION
            SELECT u.merged_id, w.merged_into_id FROM undone u JOIN was_customers.contacts w ON w.id = u.kept_id WHERE w.merged_into_id IS NOT NULL)
        SELECT DISTINCT w.workspace_id, w.deal_id, w.closing_id, c.id, w.recorded_at, EXISTS (SELECT 1 FROM undone u WHERE u.kept_id = w.contact_id)
          FROM was_customers.closing_owners w JOIN customers.deals d ON d.id = w.deal_id
          JOIN customers.contacts c ON c.id = w.contact_id OR c.id IN (SELECT u.merged_id FROM undone u WHERE u.kept_id = w.contact_id)
         WHERE NOT EXISTS (SELECT 1 FROM customers.closing_owners t WHERE t.closing_id = w.closing_id);
        INSERT INTO customers.closing_owners (workspace_id, deal_id, closing_id, contact_id, recorded_at)
        SELECT workspace_id, deal_id, closing_id, contact_id, recorded_at FROM kept_owners ON CONFLICT DO NOTHING;
    END IF;
END $$;
-- Who referred each customer, as it is now: one removed or erased after the backup does not come back.
CALL pg_temp.replace_rows('customers.referrals',
    'EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id) AND EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.referrer_id)');
-- What each customer looks for, the same: one changed, emptied or erased since does not come back.
CALL pg_temp.replace_rows('customers.property_searches', 'EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)');
DO $$ BEGIN
    IF to_regclass('customers.ownership_requests') IS NOT NULL THEN
        DELETE FROM customers.ownership_requests;
        INSERT INTO customers.ownership_requests
        SELECT w.* FROM was_customers.ownership_requests w JOIN customers.contacts c ON c.id = w.contact_id;
    END IF;
END $$;
DO $$ BEGIN
    IF to_regclass('customers.owner_notices') IS NOT NULL THEN
        DELETE FROM customers.owner_notices;
        INSERT INTO customers.owner_notices
            (id, workspace_id, member_id, contact_id, deal_id, kind, actor_member_id, fields, removed_user_ids, previous_value, occurred_at, seen_at, emailed_on)
        SELECT w.id, w.workspace_id, w.member_id, w.contact_id, d.id, w.kind, w.actor_member_id, w.fields, w.removed_user_ids, w.previous_value, w.occurred_at, w.seen_at, w.emailed_on
          FROM was_customers.owner_notices w JOIN customers.contacts c ON c.id = w.contact_id
          LEFT JOIN customers.deals d ON d.id = w.deal_id
         -- A version from before what who left passes on refuses its notice.
         WHERE (w.kind <> 'customer_request' OR to_regclass('customers.broker_requests') IS NOT NULL)
           AND (w.kind <> 'erasure_items' OR to_regclass('customers.confirmed_erasures') IS NOT NULL);
        -- A version from before the notices about a property has no place for them.
        IF to_regclass('properties.properties') IS NOT NULL AND EXISTS (SELECT FROM information_schema.columns
                    WHERE table_schema = 'customers' AND table_name = 'owner_notices' AND column_name = 'property_id') THEN
            INSERT INTO customers.owner_notices
                (id, workspace_id, member_id, property_id, kind, actor_member_id, fields, occurred_at, seen_at, emailed_on)
            SELECT w.id, w.workspace_id, w.member_id, w.property_id, w.kind, w.actor_member_id, w.fields, w.occurred_at, w.seen_at, w.emailed_on
              FROM was_customers.owner_notices w JOIN properties.properties p ON p.id = w.property_id;
        END IF;
        DELETE FROM customers.owner_notice_emails;
        INSERT INTO customers.owner_notice_emails SELECT * FROM was_customers.owner_notice_emails;
    END IF;
END $$;
-- Requests of a person to be erased, with their terms: an answer given after the backup stays given.
DO $$ BEGIN
    IF to_regclass('customers.erasure_requests') IS NOT NULL THEN
        DELETE FROM customers.erasure_closings;
        CALL pg_temp.replace_rows('customers.erasure_requests', 'w.contact_id IN (SELECT id FROM customers.contacts)');
        INSERT INTO customers.erasure_closings
        SELECT w.* FROM was_customers.erasure_closings w JOIN customers.erasure_requests r ON r.id = w.request_id
          JOIN customers.deals d ON d.id = w.deal_id;
        -- The deals are the ones of the backup, so what waits for them is asked again.
        UPDATE customers.erasure_requests r SET retained_until = NULL,
               question_since = CASE WHEN waits THEN coalesce(question_since, now()) END,
               question_told_on = CASE WHEN waits THEN coalesce(question_told_on, (now() AT TIME ZONE 'America/Sao_Paulo')::date) END
          FROM (SELECT o.id, o.closing_refused_at IS NULL AND EXISTS (
                    SELECT 1 FROM customers.erasure_closings h JOIN customers.deals d ON d.id = h.deal_id AND d.closing_id = h.closing_id
                     WHERE h.request_id = o.id AND h.confirmed_at IS NULL) AS waits
                  FROM customers.erasure_requests o WHERE o.status = 'open') AS open_ones
         WHERE r.id = open_ones.id;
        DELETE FROM customers.erasure_request_emails;
        INSERT INTO customers.erasure_request_emails SELECT * FROM was_customers.erasure_request_emails;
    END IF;
    -- The properties are the ones of the backup: what leaves with the person is confirmed again.
    IF to_regclass('customers.confirmed_erasures') IS NOT NULL THEN
        DELETE FROM customers.confirmed_erasures;
    END IF;
END $$;
CALL pg_temp.copy_rows('customers.follow_ups', '{workspace_id,contact_id,deal_id,action_id,action_user_id}', $$w.action = '' OR w.deleted_at IS NOT NULL$$);
-- Who left, before the API runs: these rows say who still takes part, and what goes with each one.
DO $$ BEGIN
    IF to_regclass('customers.departures') IS NOT NULL THEN
        UPDATE customers.follow_ups t SET assignee_id = NULL
          FROM was_customers.follow_ups w WHERE w.id = t.id AND w.assignee_id IS NULL;
        IF to_regclass('customers.departure_packages') IS NOT NULL THEN
            DELETE FROM customers.departure_package_files;
            DELETE FROM customers.departure_package_fields;
            DELETE FROM customers.departure_package_deals;
            DELETE FROM customers.departure_packages;
            DELETE FROM customers.departure_follow_ups;
        END IF;
        IF to_regclass('customers.departure_referrals') IS NOT NULL THEN
            DELETE FROM customers.departure_referrals;
        END IF;
        IF to_regclass('customers.departure_losses') IS NOT NULL THEN
            DELETE FROM customers.departure_losses;
        END IF;
        IF to_regclass('customers.broker_requests') IS NOT NULL THEN
            DELETE FROM customers.broker_requests;
        END IF;
        IF to_regclass('customers.departure_requests') IS NOT NULL THEN
            DELETE FROM customers.departure_requests;
        END IF;
        IF to_regclass('customers.departure_settlements') IS NOT NULL THEN
            DELETE FROM customers.departure_contests;
            DELETE FROM customers.departure_commissions;
            DELETE FROM customers.departure_settlements;
        END IF;
        DELETE FROM customers.departure_files;
        DELETE FROM customers.departure_fields;
        DELETE FROM customers.departure_deals;
        DELETE FROM customers.departure_contacts;
        DELETE FROM customers.departures;
        CALL pg_temp.replace_rows('customers.departures');
        CALL pg_temp.replace_rows('customers.departure_contacts', 'w.contact_id IN (SELECT id FROM customers.contacts)');
        INSERT INTO customers.departure_fields
        SELECT w.* FROM was_customers.departure_fields w JOIN customers.contacts c ON c.id = w.contact_id;
        INSERT INTO customers.departure_files
        SELECT w.* FROM was_customers.departure_files w JOIN customers.contacts c ON c.id = w.contact_id
          JOIN customers.contact_documents d ON d.id = w.document_id;
        CALL pg_temp.replace_rows('customers.departure_deals', 'w.deal_id IN (SELECT id FROM customers.deals)');
    END IF;
END $$;
-- Whole, also of a deal the backup does not have.
CALL pg_temp.replace_rows('customers.departure_settlements');
CALL pg_temp.replace_rows('customers.departure_commissions');
CALL pg_temp.replace_rows('customers.departure_contests');
-- What a customer asked for: an erasure already asked for goes on, also of one the backup does not have.
CALL pg_temp.replace_rows('customers.departure_requests');
CALL pg_temp.replace_rows('customers.broker_requests');
-- Accounts erased whole since the backup: the cleanup goes on looking for their files.
CALL pg_temp.replace_rows('customers.erased_accounts');
-- What the operation decided to go on without, and what it gave up deciding.
CALL pg_temp.replace_rows('customers.departure_losses');
CALL pg_temp.replace_rows('properties.departure_losses');
CALL pg_temp.replace_rows('customers.departure_follow_ups', 'w.follow_up_id IN (SELECT id FROM customers.follow_ups)');
-- Whole, also of a customer the backup does not have: the package does not depend on the original.
CALL pg_temp.replace_rows('customers.departure_packages');
CALL pg_temp.replace_rows('customers.departure_package_files');
CALL pg_temp.replace_rows('customers.departure_package_fields');
CALL pg_temp.replace_rows('customers.departure_package_deals');
CALL pg_temp.replace_rows('customers.departure_referrals');
-- Whoever was told stays told, and the documents erased at the end of the term stay erased.
CALL pg_temp.replace_rows('customers.departure_wait_emails');
DO $$ BEGIN
    IF EXISTS (SELECT 1 FROM by_the_term WHERE comes_from = 'package') THEN
        DELETE FROM customers.departure_packages WHERE id IN (SELECT id FROM packages_again);
        INSERT INTO customers.departure_packages SELECT * FROM packages_again;
        INSERT INTO customers.departure_package_files SELECT * FROM package_files_again;
        INSERT INTO customers.departure_package_fields SELECT * FROM package_fields_again;
        INSERT INTO customers.departure_package_deals AS now SELECT * FROM package_deals_again
            ON CONFLICT (departure_id, deal_id) DO UPDATE SET content = coalesce(now.content, excluded.content);
    END IF;
END $$;
-- A customer who arrived after the backup is not in the individual account any more: the arrival runs again, from
-- the package of the backup when the original is gone, and after another copy when it is still in the agency.
-- Not of who was erased or removed there, nor of who has nowhere to come from: the empty package stays.
DO $$ BEGIN
    IF to_regclass('customers.arrivals') IS NOT NULL THEN
        UPDATE customers.arrivals a SET missing_files = '{}'
          FROM customers.contacts c WHERE c.id = a.contact_id AND c.anonymized_at IS NOT NULL;
        IF to_regclass('was_customers.arrivals') IS NOT NULL THEN
            CREATE TEMP TABLE arriving_again (departure_id uuid, contact_id uuid) ON COMMIT DROP;
            WITH again AS (
            DELETE FROM customers.departure_packages p WHERE p.arrived_at IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM customers.arrivals a WHERE a.package_id = p.id)
               AND NOT EXISTS (
                SELECT 1 FROM was_customers.arrivals w JOIN was_customers.contacts c ON c.id = w.contact_id
                  JOIN was_customers.contacts kept ON kept.id = coalesce(c.merged_into_id, c.id)
                 WHERE w.package_id = p.id AND (kept.anonymized_at IS NOT NULL OR kept.deleted_at IS NOT NULL))
               AND NOT EXISTS (
                SELECT 1 FROM by_the_term t
                 WHERE t.departure_id = p.departure_id AND t.contact_id = p.contact_id AND t.comes_from = 'nowhere')
            RETURNING p.departure_id, p.contact_id)
            INSERT INTO arriving_again SELECT * FROM again
            UNION ALL SELECT departure_id, contact_id FROM by_the_term WHERE comes_from = 'package';
            -- With no arrival to say it, only the package tells who was erased there from who was removed: a property
            -- of theirs that is still to arrive would bring the address.
            UPDATE customers.departure_packages p SET erased_at = p.arrived_at, arrived_at = NULL
              FROM was_customers.arrivals w JOIN was_customers.contacts c ON c.id = w.contact_id
              JOIN was_customers.contacts kept ON kept.id = coalesce(c.merged_into_id, c.id)
             WHERE w.package_id = p.id AND p.arrived_at IS NOT NULL AND kept.anonymized_at IS NOT NULL
               AND NOT EXISTS (SELECT 1 FROM customers.arrivals a WHERE a.package_id = p.id);
            -- They had read that there was no term: until the new arrival there is one, and it starts now.
            IF to_regclass('customers.departure_requests') IS NOT NULL THEN
                UPDATE customers.departure_requests r SET answer_until = current_date + 10, answer_at_most = NULL, told_at = NULL, next_tell_at = NULL
                  FROM arriving_again again
                 WHERE r.departure_id = again.departure_id AND r.contact_id = again.contact_id
                   AND r.kind = 'erasure' AND r.answer IS NULL;
            END IF;
        END IF;
        DELETE FROM customers.departure_package_deals k WHERE k.content IS NULL
           AND NOT EXISTS (SELECT 1 FROM customers.deals d WHERE d.id = k.arrived_as);
        UPDATE customers.departure_package_deals k SET arrived_as = NULL WHERE k.arrived_as IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM customers.deals d WHERE d.id = k.arrived_as);
    END IF;
END $$;
CALL pg_temp.copy_rows('customers.deal_checklist_items', '{workspace_id,deal_id}', $$w.text = '' OR w.deleted_at IS NOT NULL$$);
CALL pg_temp.keep_empty('customers.lead_submissions', '{page_url}', 'lead_id');
DELETE FROM customers.contact_labels t USING customers.contacts c
 WHERE c.id = t.contact_id AND c.anonymized_at IS NOT NULL;
DELETE FROM customers.contact_data_facts t USING was_customers.contacts c
 WHERE c.id = t.contact_id AND c.merged_into_id IS NULL AND NOT EXISTS (
    SELECT 1 FROM was_customers.contact_data_facts w
     WHERE w.contact_id = t.contact_id AND w.block = t.block AND w.member_id = t.member_id);
UPDATE customers.contact_data_facts t SET kept_value = NULL
  FROM was_customers.contact_data_facts w
 WHERE w.contact_id = t.contact_id AND w.block = t.block AND w.member_id = t.member_id AND w.kept_value IS NULL;

-- The chat, only as it is now: a conversation that was erased and a choice that was undone never come from the backup.
-- A conversation of a membership that was lost stays out, because nobody could open it or erase it.
CALL pg_temp.replace_rows('assistant.account_choices', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
CALL pg_temp.replace_rows('assistant.person_acceptances', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
CALL pg_temp.replace_rows('assistant.personal_book_choices', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
CALL pg_temp.replace_rows('assistant.conversations', 'w.member_id IN (SELECT id FROM auth.members)');
CALL pg_temp.replace_rows('assistant.messages', 'w.conversation_id IN (SELECT id FROM assistant.conversations)');
CALL pg_temp.replace_rows('assistant.conversation_records', 'w.conversation_id IN (SELECT id FROM assistant.conversations)');
-- Every call, also of an account that was lost: the general ceiling adds them all.
CALL pg_temp.replace_rows('assistant.model_calls');
CALL pg_temp.replace_rows('assistant.spend_warnings');
-- The same for the broker's own templates of contracts: a removed one, whose text was erased, stays removed.
CALL pg_temp.replace_rows('customers.contract_templates', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
-- The same for what each person arranged for themselves.
CALL pg_temp.replace_rows('dashboards.dashboards', 'w.member_id IN (SELECT id FROM auth.members)');

-- Properties: the removed and the anonymized ones as they are now, with their history, what was emptied, and who owns each one. The photos, files and authorizations of all of them as they are now, because the files are not in the backup of the database. A code is never given twice.
CREATE TEMP TABLE ownerless_properties (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE signerless_authorizations (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE guessed_owners (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE guessed_signers (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE partyless_rentals (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE guessed_rentals (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE brokerless_properties (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE sale_only_rentals (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE lost_rentals (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE lost_rental_parties (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE lost_developments (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE lost_units (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE lost_paid_rentals (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE receiverless_rentals (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE guessed_transfers (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE guessed_receivers (id uuid) ON COMMIT DROP;
-- A merge made after the backup is undone, so what it moved goes back to who had it in the backup.
CREATE TEMP TABLE undone_merges ON COMMIT DROP AS
WITH RECURSIVE undone AS (
    SELECT w.id AS merged_id, w.merged_into_id AS kept_id FROM was_customers.contacts w JOIN customers.contacts t ON t.id = w.id
     WHERE w.merged_into_id IS NOT NULL AND t.merged_into_id IS NULL
    UNION
    SELECT u.merged_id, w.merged_into_id FROM undone u JOIN was_customers.contacts w ON w.id = u.kept_id WHERE w.merged_into_id IS NOT NULL)
SELECT * FROM undone;
-- Developments: all of them as they are now, so that no old price is in force again. They have nobody's personal data.
-- The units and the reservations too: a customer anonymized after the backup is in none of them. The deals that the
-- backup does not have leave their reservations, which ask for an answer.
DO $$ BEGIN
    IF to_regclass('was_properties.developments') IS NULL THEN
        RETURN;
    END IF;
    IF to_regclass('properties.developments') IS NULL THEN
        INSERT INTO lost_developments SELECT w.id FROM was_properties.developments w;
        RETURN;
    END IF;
    DELETE FROM properties.photos WHERE development_id IS NOT NULL OR floor_plan_id IS NOT NULL;
    IF to_regclass('properties.units') IS NOT NULL THEN
        DELETE FROM properties.unit_history;
        DELETE FROM properties.unit_reservations;
        DELETE FROM properties.units;
    END IF;
    IF to_regclass('properties.development_files') IS NOT NULL THEN
        DELETE FROM properties.development_files;
    END IF;
    DELETE FROM properties.development_history;
    DELETE FROM properties.price_lists;
    DELETE FROM properties.floor_plans;
    DELETE FROM properties.developments;
    CALL pg_temp.replace_rows('properties.developers', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('properties.developments', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('properties.floor_plans', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
    CALL pg_temp.replace_rows('properties.price_lists', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
    CALL pg_temp.replace_rows('properties.price_list_prices', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
    CALL pg_temp.replace_rows('properties.price_list_changes', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
    CALL pg_temp.replace_rows('properties.development_files', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
    CALL pg_temp.replace_rows('properties.development_history', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
    IF to_regclass('properties.units') IS NOT NULL THEN
        CALL pg_temp.replace_rows('properties.units', 'EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)');
        CALL pg_temp.replace_rows('properties.unit_reservations', 'EXISTS (SELECT 1 FROM properties.units u WHERE u.id = w.unit_id)');
        CALL pg_temp.replace_rows('properties.unit_history', 'EXISTS (SELECT 1 FROM properties.units u WHERE u.id = w.unit_id)');
        UPDATE properties.unit_reservations r SET deal_id = NULL
         WHERE deal_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM customers.deals d WHERE d.id = r.deal_id);
    ELSIF to_regclass('was_properties.units') IS NOT NULL THEN
        INSERT INTO lost_units SELECT w.id FROM was_properties.units w;
    END IF;
    INSERT INTO lost_developments
    SELECT w.id FROM was_properties.developments w WHERE NOT EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.id);
    UPDATE properties.developments SET photos_version = photos_version + 1;
    UPDATE properties.floor_plans SET photos_version = photos_version + 1;
END $$;
-- A copy for a broker who left is as it is now, as the one of a customer. A property that arrived after the backup is not
-- in the individual account any more: it comes from the original of the agency, or else from the package of the backup,
-- or else from the original there. With none, or when somebody of that last one asked to be erased, a person decides.
-- One erased or removed in the individual account is not here.
CREATE TEMP TABLE properties_again (package_id uuid, property_id uuid, comes_from text) ON COMMIT DROP;
CREATE TEMP TABLE property_files_again (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE erased_by_the_term (id uuid) ON COMMIT DROP;
CREATE TEMP TABLE uncopied_properties (id uuid) ON COMMIT DROP;
DO $$ DECLARE
    child text;
BEGIN
    IF to_regclass('properties.departure_packages') IS NULL OR to_regclass('was_properties.departure_packages') IS NULL THEN
        RETURN;
    END IF;
    INSERT INTO properties_again
    SELECT k.id, k.property_id, CASE
           WHEN b.id IS NOT NULL AND o.id IS NOT NULL AND o.anonymized_at IS NULL AND d.original_erased_at IS NULL THEN 'original'
           WHEN d.original_erased_at IS NULL THEN 'nowhere'
           WHEN EXISTS (SELECT 1 FROM properties.departure_packages p WHERE p.id = k.id AND p.content IS NOT NULL) THEN 'package'
           WHEN b.anonymized_at IS NULL AND EXISTS (SELECT 1 FROM properties.departure_properties p
                 WHERE p.property_id = b.id AND p.left_at IS NOT NULL AND p.original_erased_at IS NULL)
            AND NOT EXISTS (
                SELECT 1 FROM was_properties.departure_package_people q
                  LEFT JOIN customers.contacts c ON c.id = q.contact_id
                  JOIN asked_to_be_erased asked ON asked.contact_id IN (q.contact_id, c.merged_into_id)
                 WHERE q.package_id = k.id) THEN 'backup'
           ELSE 'nowhere' END
      FROM was_properties.departure_packages k
      JOIN was_properties.properties there ON there.id = k.arrived_as
      LEFT JOIN was_properties.properties o ON o.id = k.property_id
      LEFT JOIN was_properties.departure_properties d ON d.property_id = k.property_id
      LEFT JOIN properties.properties b ON b.id = k.property_id
     WHERE there.anonymized_at IS NULL AND there.deleted_at IS NULL
       AND NOT EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = k.arrived_as);
    INSERT INTO erased_by_the_term
    SELECT property_id FROM was_properties.departure_properties WHERE original_erased_at IS NOT NULL
       AND property_id NOT IN (SELECT property_id FROM properties_again WHERE comes_from = 'backup');
    INSERT INTO uncopied_properties
    SELECT d.property_id FROM was_properties.departure_properties d JOIN was_properties.properties o ON o.id = d.property_id
     WHERE o.anonymized_at IS NULL AND NOT EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = d.property_id)
       AND NOT EXISTS (SELECT 1 FROM was_properties.departure_packages k WHERE k.property_id = d.property_id);

    CREATE TEMP TABLE property_packages_again ON COMMIT DROP AS
    SELECT k.* FROM properties.departure_packages k JOIN properties_again a ON a.package_id = k.id WHERE a.comes_from = 'package';
    FOREACH child IN ARRAY ARRAY['people', 'files', 'rentals'] LOOP
        EXECUTE format('CREATE TEMP TABLE %I ON COMMIT DROP AS
            SELECT t.* FROM properties.%I t WHERE t.package_id IN (SELECT id FROM property_packages_again)',
            'package_' || child || '_of_properties', 'departure_package_' || child);
    END LOOP;
    -- A photo that had not arrived yet is still in the storage.
    INSERT INTO property_files_again
    SELECT f.id FROM package_files_of_properties f WHERE f.storage_key IS NOT NULL
       AND NOT EXISTS (SELECT 1 FROM was_properties.departure_package_files w WHERE w.id = f.id);

    IF EXISTS (SELECT 1 FROM properties_again WHERE comes_from = 'backup') THEN
        CREATE TEMP TABLE originals_again ON COMMIT DROP AS SELECT property_id AS id FROM properties_again WHERE comes_from = 'backup';
        CREATE TEMP TABLE authorizations_again ON COMMIT DROP AS
        SELECT id FROM properties.authorizations WHERE property_id IN (SELECT id FROM originals_again);
        CREATE TEMP TABLE rentals_again ON COMMIT DROP AS
        SELECT id FROM properties.rentals WHERE property_id IN (SELECT id FROM originals_again);
        INSERT INTO property_files_again
        SELECT id FROM properties.photos WHERE property_id IN (SELECT id FROM originals_again)
        UNION ALL SELECT id FROM properties.documents WHERE property_id IN (SELECT id FROM originals_again)
        UNION ALL SELECT id FROM properties.authorizations WHERE id IN (SELECT id FROM authorizations_again) AND storage_key IS NOT NULL
        UNION ALL SELECT id FROM properties.rental_files WHERE rental_id IN (SELECT id FROM rentals_again);
        CALL pg_temp.keep_backup('properties.properties', 'w.id IN (SELECT id FROM originals_again)');
        FOREACH child IN ARRAY ARRAY['owners', 'price_changes', 'history', 'photos', 'documents', 'authorizations', 'rentals'] LOOP
            CALL pg_temp.keep_backup('properties.' || child, 'w.property_id IN (SELECT id FROM originals_again)');
        END LOOP;
        FOREACH child IN ARRAY ARRAY['authorization_signers', 'authorization_events'] LOOP
            CALL pg_temp.keep_backup('properties.' || child, 'w.authorization_id IN (SELECT id FROM authorizations_again)');
        END LOOP;
        FOREACH child IN ARRAY ARRAY['rental_parties', 'rental_adjustments', 'rental_events', 'rental_files', 'rental_controls',
                                     'rental_months', 'rental_month_records', 'rental_month_events'] LOOP
            CALL pg_temp.keep_backup('properties.' || child, 'w.rental_id IN (SELECT id FROM rentals_again)');
        END LOOP;
        IF to_regclass('was_properties.rental_earlier_amounts') IS NOT NULL AND to_regclass('properties.rental_earlier_amounts') IS NOT NULL THEN
            CALL pg_temp.keep_backup('properties.rental_earlier_amounts', 'w.rental_id IN (SELECT id FROM rentals_again)');
        END IF;
    END IF;
END $$;
DO $$ DECLARE
    photo_owner text := 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)';
    of_a_kept_property text := 'EXISTS (SELECT 1 FROM was_properties.properties o JOIN properties.properties p ON p.id = o.id
        WHERE o.id = w.property_id AND (o.deleted_at IS NOT NULL OR o.anonymized_at IS NOT NULL OR o.id IN (SELECT id FROM erased_by_the_term)))';
BEGIN
    IF to_regclass('properties.properties') IS NOT NULL AND to_regclass('was_properties.properties') IS NOT NULL THEN
        CALL pg_temp.copy_rows('properties.properties', '{workspace_id,action_id,code_number}',
            'w.deleted_at IS NOT NULL OR w.anonymized_at IS NOT NULL OR w.id IN (SELECT id FROM erased_by_the_term)');
        DELETE FROM properties.price_changes WHERE property_id IN (SELECT id FROM erased_by_the_term);
        DELETE FROM properties.history WHERE property_id IN (SELECT id FROM erased_by_the_term);
        CALL pg_temp.keep_empty('properties.properties',
            '{condominium_name,zip_code,street,street_number,complement,block,unit,description,private_notes,registry_number,registry_number_hash}');
        IF EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'properties.properties'::regclass AND attname = 'belongs_to')
            AND EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'was_properties.properties'::regclass AND attname = 'belongs_to') THEN
            UPDATE properties.properties t SET belongs_to = w.belongs_to, captor_member_id = w.captor_member_id
              FROM was_properties.properties w WHERE w.id = t.id;
            -- Of who entered the team after the backup. One of the broker does not go to the agency by itself.
            UPDATE properties.properties t SET captor_member_id = NULL
             WHERE t.belongs_to = 'agency' AND NOT EXISTS (SELECT 1 FROM auth.members m WHERE m.id = t.captor_member_id);
            INSERT INTO brokerless_properties
            SELECT t.id FROM properties.properties t JOIN was_properties.properties w ON w.id = t.id
             WHERE t.belongs_to = 'captor' AND t.deleted_at IS NULL AND to_jsonb(w) ->> 'leaving_since' IS NULL
               AND NOT EXISTS (SELECT 1 FROM auth.members m WHERE m.id = t.captor_member_id);
        END IF;
        IF EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'properties.properties'::regclass AND attname = 'leaving_since')
            AND EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'was_properties.properties'::regclass AND attname = 'leaving_since') THEN
            UPDATE properties.properties t SET leaving_since = w.leaving_since, transferred_at = w.transferred_at
              FROM was_properties.properties w WHERE w.id = t.id;
            CALL pg_temp.replace_rows('properties.departure_properties', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)');
        END IF;
        CALL pg_temp.replace_rows('properties.price_changes', of_a_kept_property, true);
        -- A version from before the referrals refuses their lines.
        IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'properties.history'::regclass AND attname = 'referrer_ids') THEN
            of_a_kept_property := of_a_kept_property || ' AND w.sections <> ''{referral}''';
        END IF;
        CALL pg_temp.replace_rows('properties.history', of_a_kept_property, true);
        IF to_regclass('properties.photos') IS NOT NULL AND to_regclass('was_properties.photos') IS NOT NULL THEN
            -- Without its row, the API erases the image for good in less than an hour.
            IF to_regclass('properties.developments') IS NOT NULL AND to_regclass('was_properties.developments') IS NOT NULL THEN
                photo_owner := photo_owner || ' OR EXISTS (SELECT 1 FROM properties.developments d WHERE d.id = w.development_id)
                    OR EXISTS (SELECT 1 FROM properties.floor_plans f WHERE f.id = w.floor_plan_id)';
            END IF;
            CALL pg_temp.replace_rows('properties.photos', photo_owner);
            CALL pg_temp.replace_rows('properties.photo_logos', 'EXISTS (SELECT 1 FROM auth.workspaces a WHERE a.id = w.workspace_id)');
            -- A version from before the logos looks for the photos by other names: it makes them again from the originals.
            IF to_regclass('properties.photo_logos') IS NULL AND to_regclass('was_properties.photo_logos') IS NOT NULL THEN
                UPDATE properties.photos t SET status = 'preparing', version_widths = '{}', version_heights = '{}',
                       versions_bytes = 6000000, attempts = 0, next_attempt_at = now()
                  FROM was_properties.photos w WHERE w.id = t.id AND w.logo_version > 0 AND w.status = 'ready';
            END IF;
            UPDATE properties.properties t SET photos_version = greatest(t.photos_version, w.photos_version) + 1
              FROM was_properties.properties w WHERE w.id = t.id;
        END IF;
        IF to_regclass('properties.documents') IS NOT NULL AND to_regclass('was_properties.documents') IS NOT NULL THEN
            CALL pg_temp.replace_rows('properties.documents', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)');
        END IF;
        -- Who asked and who answered since the backup. The sides themselves were set above.
        IF to_regclass('properties.side_requests') IS NOT NULL AND to_regclass('was_properties.side_requests') IS NOT NULL THEN
            CALL pg_temp.replace_rows('properties.side_requests', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)');
        END IF;
        IF to_regclass('properties.owners') IS NOT NULL THEN
            CREATE TEMP TABLE backup_owners ON COMMIT DROP AS SELECT * FROM properties.owners;
            CALL pg_temp.replace_rows('properties.owners', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)
                AND EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)');
            CREATE TEMP TABLE moved_owners ON COMMIT DROP AS
            SELECT b.*, u.kept_id FROM backup_owners b JOIN undone_merges u ON u.merged_id = b.contact_id
              JOIN was_properties.owners w ON w.property_id = b.property_id AND w.contact_id = u.kept_id;
            DELETE FROM properties.owners t USING moved_owners m
             WHERE t.property_id = m.property_id AND t.contact_id = m.kept_id AND NOT EXISTS (
                SELECT 1 FROM backup_owners b WHERE b.property_id = t.property_id AND b.contact_id = t.contact_id);
            INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at)
            SELECT workspace_id, property_id, contact_id, linked_by_member_id, linked_at FROM moved_owners ON CONFLICT DO NOTHING;
            -- Merged into a record that is lost: without an owner of the backup to go back to, all the ones merged into it.
            WITH linked AS (INSERT INTO properties.owners (workspace_id, property_id, contact_id, linked_by_member_id, linked_at)
            SELECT w.workspace_id, w.property_id, u.merged_id, w.linked_by_member_id, w.linked_at
              FROM was_properties.owners w JOIN undone_merges u ON u.kept_id = w.contact_id
              JOIN properties.properties p ON p.id = w.property_id
             WHERE NOT EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)
               AND NOT EXISTS (SELECT 1 FROM moved_owners m WHERE m.property_id = w.property_id AND m.kept_id = w.contact_id)
                ON CONFLICT DO NOTHING RETURNING property_id)
            INSERT INTO guessed_owners SELECT DISTINCT property_id FROM linked;
            INSERT INTO ownerless_properties
            SELECT p.id FROM properties.properties p
             WHERE p.anonymized_at IS NULL AND EXISTS (SELECT 1 FROM was_properties.owners w WHERE w.property_id = p.id)
               AND NOT EXISTS (SELECT 1 FROM properties.owners o WHERE o.property_id = p.id);
        END IF;
        -- Who referred each property, as it is now: one removed or erased after the backup does not come back.
        CALL pg_temp.replace_rows('properties.referrals', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)
            AND (w.referrer_id IS NULL OR EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.referrer_id))
            AND NOT EXISTS (SELECT 1 FROM properties.owners o WHERE o.property_id = w.property_id AND o.contact_id = w.referrer_id)');
        IF (SELECT count(*) FROM pg_attribute WHERE attname = 'referrer_ids' AND NOT attisdropped
              AND attrelid IN (to_regclass('properties.history'), to_regclass('was_properties.history'))) = 2 THEN
            -- Nor the reason of one, once it was erased.
            UPDATE properties.history t SET referral_reason = NULL, referrer_ids = NULL
              FROM was_properties.history w WHERE w.id = t.id AND t.referrer_ids IS NOT NULL
               AND (w.referrer_ids IS NULL OR t.property_id IN (SELECT property_id FROM properties_again WHERE comes_from = 'backup'));
        END IF;
        IF to_regclass('properties.authorizations') IS NOT NULL AND to_regclass('was_properties.authorizations') IS NOT NULL THEN
            CREATE TEMP TABLE backup_signers ON COMMIT DROP AS SELECT * FROM properties.authorization_signers;
            DELETE FROM properties.authorization_signers;
            DELETE FROM properties.authorization_events;
            CALL pg_temp.replace_rows('properties.authorizations', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)');
            CALL pg_temp.replace_rows('properties.authorization_events', 'EXISTS (SELECT 1 FROM properties.authorizations a WHERE a.id = w.authorization_id)');
            CALL pg_temp.replace_rows('properties.authorization_signers', 'EXISTS (SELECT 1 FROM properties.authorizations a WHERE a.id = w.authorization_id)
                AND EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)');
            CREATE TEMP TABLE moved_signers ON COMMIT DROP AS
            SELECT b.*, u.kept_id FROM backup_signers b JOIN undone_merges u ON u.merged_id = b.contact_id
              JOIN was_properties.authorization_signers w ON w.authorization_id = b.authorization_id AND w.contact_id = u.kept_id;
            DELETE FROM properties.authorization_signers t USING moved_signers m
             WHERE t.authorization_id = m.authorization_id AND t.contact_id = m.kept_id AND NOT EXISTS (
                SELECT 1 FROM backup_signers b WHERE b.authorization_id = t.authorization_id AND b.contact_id = t.contact_id);
            INSERT INTO properties.authorization_signers (workspace_id, authorization_id, contact_id)
            SELECT workspace_id, authorization_id, contact_id FROM moved_signers ON CONFLICT DO NOTHING;
            WITH linked AS (INSERT INTO properties.authorization_signers (workspace_id, authorization_id, contact_id)
            SELECT w.workspace_id, w.authorization_id, u.merged_id
              FROM was_properties.authorization_signers w JOIN undone_merges u ON u.kept_id = w.contact_id
              JOIN properties.authorizations a ON a.id = w.authorization_id
             WHERE NOT EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)
               AND NOT EXISTS (SELECT 1 FROM moved_signers m WHERE m.authorization_id = w.authorization_id AND m.kept_id = w.contact_id)
                ON CONFLICT DO NOTHING RETURNING authorization_id)
            INSERT INTO guessed_signers SELECT DISTINCT authorization_id FROM linked;
            INSERT INTO signerless_authorizations
            SELECT a.id FROM properties.authorizations a
             WHERE NOT EXISTS (SELECT 1 FROM properties.authorization_signers s WHERE s.authorization_id = a.id);
        END IF;
        -- Rentals: every one of a property that exists is as it is now, never as in the backup, which has the reason and the people that were erased.
        IF to_regclass('properties.rentals') IS NOT NULL AND to_regclass('was_properties.rentals') IS NOT NULL THEN
            CREATE TEMP TABLE backup_parties ON COMMIT DROP AS SELECT * FROM properties.rental_parties;
            CREATE TEMP TABLE backup_rented ON COMMIT DROP AS SELECT property_id FROM properties.rentals WHERE ended_on IS NULL;
            DELETE FROM properties.rental_files;
            DELETE FROM properties.rental_events;
            DELETE FROM properties.rental_adjustments;
            DELETE FROM properties.rental_parties;
            IF to_regclass('properties.rental_months') IS NOT NULL THEN
                CREATE TEMP TABLE backup_transfers ON COMMIT DROP AS
                SELECT id, contact_id FROM properties.rental_month_records WHERE contact_id IS NOT NULL;
                DELETE FROM properties.rental_month_events;
                DELETE FROM properties.rental_month_records;
                DELETE FROM properties.rental_months;
            END IF;
            CALL pg_temp.replace_rows('properties.rentals', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)');
            CALL pg_temp.replace_rows('properties.rental_adjustments', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            CALL pg_temp.replace_rows('properties.rental_events', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            -- A version from before the percentages does not know this name, and could not show the history.
            IF NOT EXISTS (SELECT 1 FROM pg_attribute WHERE attrelid = 'properties.rental_parties'::regclass AND attname = 'share') THEN
                UPDATE properties.rental_events SET fields = array_remove(fields, 'landlord_shares') WHERE 'landlord_shares' = ANY (fields);
            END IF;
            CALL pg_temp.replace_rows('properties.rental_files', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            CALL pg_temp.replace_rows('properties.rental_parties', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)
                AND EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)');
            -- Who each one of the undone merges was in the backup, in the same role.
            CREATE TEMP TABLE moved_parties ON COMMIT DROP AS
            SELECT b.*, u.kept_id FROM backup_parties b JOIN undone_merges u ON u.merged_id = b.contact_id
              JOIN was_properties.rental_parties w ON w.rental_id = b.rental_id AND w.role = b.role AND w.contact_id = u.kept_id;
            DELETE FROM properties.rental_parties t USING moved_parties m
             WHERE t.rental_id = m.rental_id AND t.role = m.role AND t.contact_id = m.kept_id AND NOT EXISTS (
                SELECT 1 FROM backup_parties b WHERE b.rental_id = t.rental_id AND b.role = t.role AND b.contact_id = t.contact_id);
            INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role)
            SELECT workspace_id, rental_id, contact_id, role FROM moved_parties ON CONFLICT DO NOTHING;
            -- When the backup does not say, all of them, also the one that was kept: the 5 years hold whoever it was.
            WITH linked AS (INSERT INTO properties.rental_parties (workspace_id, rental_id, contact_id, role)
            SELECT w.workspace_id, w.rental_id, u.merged_id, w.role
              FROM was_properties.rental_parties w JOIN undone_merges u ON u.kept_id = w.contact_id
              JOIN properties.rentals r ON r.id = w.rental_id
             WHERE NOT EXISTS (SELECT 1 FROM moved_parties m WHERE m.rental_id = w.rental_id AND m.role = w.role AND m.kept_id = w.contact_id)
               AND NOT EXISTS (SELECT 1 FROM backup_parties b WHERE b.rental_id = w.rental_id AND b.role = w.role AND b.contact_id = w.contact_id)
                ON CONFLICT DO NOTHING RETURNING rental_id)
            INSERT INTO guessed_rentals SELECT DISTINCT rental_id FROM linked;
            INSERT INTO partyless_rentals
            SELECT DISTINCT w.rental_id FROM was_properties.rental_parties w JOIN properties.rentals r ON r.id = w.rental_id
             WHERE NOT EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = w.contact_id)
               AND NOT EXISTS (SELECT 1 FROM undone_merges u JOIN properties.rental_parties t ON t.contact_id = u.merged_id
                                WHERE u.kept_id = w.contact_id AND t.rental_id = w.rental_id AND t.role = w.role);
            -- What was paid, received and transferred, as it is now. Who was erased does not come back to a transfer.
            CALL pg_temp.replace_rows('properties.rental_controls', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            CALL pg_temp.replace_rows('properties.rental_earlier_amounts', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            CALL pg_temp.replace_rows('properties.rental_months', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            CALL pg_temp.replace_rows('properties.rental_month_records', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            CALL pg_temp.replace_rows('properties.rental_month_events', 'EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.rental_id)');
            IF to_regclass('properties.rental_months') IS NOT NULL THEN
                -- Of an undone merge: who the backup says, or the only landlord among the ones merged.
                UPDATE properties.rental_month_records t SET contact_id = b.contact_id
                  FROM backup_transfers b JOIN undone_merges u ON u.merged_id = b.contact_id
                 WHERE b.id = t.id AND u.kept_id = t.contact_id;
                CREATE TEMP TABLE late_transfers ON COMMIT DROP AS
                SELECT t.id, t.rental_id, c.id AS contact_id, EXISTS (SELECT 1 FROM properties.rental_parties p
                        WHERE p.rental_id = t.rental_id AND p.role = 'landlord' AND p.contact_id = c.id) AS is_landlord
                  FROM properties.rental_month_records t
                  JOIN customers.contacts c ON c.id = t.contact_id OR c.id IN (SELECT u.merged_id FROM undone_merges u WHERE u.kept_id = t.contact_id)
                 WHERE t.contact_id IN (SELECT kept_id FROM undone_merges) AND NOT EXISTS (SELECT 1 FROM backup_transfers b WHERE b.id = t.id);
                CREATE TEMP TABLE known_receivers ON COMMIT DROP AS
                SELECT id, min(contact_id::text)::uuid AS contact_id FROM late_transfers WHERE is_landlord GROUP BY id HAVING count(*) = 1;
                UPDATE properties.rental_month_records t SET contact_id = k.contact_id FROM known_receivers k WHERE k.id = t.id;
                INSERT INTO guessed_transfers SELECT DISTINCT rental_id FROM late_transfers WHERE id NOT IN (SELECT id FROM known_receivers);
                INSERT INTO guessed_receivers SELECT DISTINCT contact_id FROM late_transfers WHERE id NOT IN (SELECT id FROM known_receivers);
                WITH emptied AS (UPDATE properties.rental_month_records t SET contact_id = NULL
                 WHERE t.contact_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM customers.contacts c WHERE c.id = t.contact_id) RETURNING t.rental_id)
                INSERT INTO receiverless_rentals SELECT DISTINCT rental_id FROM emptied;
            END IF;
            -- The purpose of the backup: a rental in force needs one that has rent, and the product does not change it while one is.
            INSERT INTO sale_only_rentals
            SELECT p.id FROM properties.properties p JOIN properties.rentals r ON r.property_id = p.id
             WHERE r.ended_on IS NULL AND p.purpose = 'sale';
            UPDATE properties.properties p SET purpose = 'sale_and_rent'
             WHERE p.purpose = 'sale' AND EXISTS (SELECT 1 FROM properties.rentals r WHERE r.property_id = p.id AND r.ended_on IS NULL);
            UPDATE properties.properties p SET status = 'rented'
             WHERE p.status NOT IN ('rented', 'sold') AND EXISTS (SELECT 1 FROM properties.rentals r WHERE r.property_id = p.id AND r.ended_on IS NULL);
            UPDATE properties.properties p SET status = 'off_market'
             WHERE p.status = 'rented' AND p.id IN (SELECT property_id FROM backup_rented)
               AND NOT EXISTS (SELECT 1 FROM properties.rentals r WHERE r.property_id = p.id AND r.ended_on IS NULL);
        END IF;
        -- The texts of the ad are the ones of the backup, but not of what was erased since, and a removed one stays removed.
        IF to_regclass('properties.ad_texts') IS NOT NULL THEN
            DELETE FROM properties.ad_texts t USING properties.properties p WHERE p.id = t.property_id AND p.anonymized_at IS NOT NULL;
            IF to_regclass('was_properties.ad_texts') IS NOT NULL THEN
                UPDATE properties.ad_texts t SET body = NULL, version = w.version FROM was_properties.ad_texts w
                 WHERE w.property_id = t.property_id AND w.channel = t.channel AND w.body IS NULL;
            END IF;
        END IF;
        -- What is on the site is what is on it now: nothing taken off comes back. What it shows of a property follows the
        -- property, and one whose district, city or state is not the one checked is to be checked again.
        IF to_regclass('properties.site_listings') IS NOT NULL THEN
            -- Before the copies, whose key does not close an offer.
            IF to_regclass('properties.catalogue_offers') IS NOT NULL THEN
                DELETE FROM properties.catalogue_offers;
            END IF;
            -- Also of a property removed: only an offer held by our team keeps its copy there, and the hold goes with it.
            CALL pg_temp.replace_rows('properties.site_listings', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id
                AND p.anonymized_at IS NULL)');
            CALL pg_temp.replace_rows('properties.site_listing_photos', 'EXISTS (SELECT 1 FROM properties.site_listings l WHERE l.property_id = w.property_id)
                AND EXISTS (SELECT 1 FROM properties.photos f WHERE f.id = w.photo_id)');
            UPDATE properties.site_listings l
               SET (code_number, category, sale_price_cents, accepts_financing, accepts_exchange, rent_cents, guarantees,
                    available_from, condominium_fee_cents, property_tax_cents, property_tax_period, private_area, total_area,
                    bedrooms, suites, bathrooms, parking_spaces, rooms, floors, built_in, furnished, private_bathroom,
                    state, city, district, is_chosen, highlight_position, is_checked, version, changed_at)
                 = (p.code_number, p.category, p.sale_price_cents, p.accepts_financing, p.accepts_exchange, p.rent_cents, p.guarantees,
                    p.available_from, p.condominium_fee_cents, p.property_tax_cents, p.property_tax_period, p.private_area, p.total_area,
                    p.bedrooms, p.suites, p.bathrooms, p.parking_spaces, p.rooms, p.floors, p.built_in, p.furnished, p.private_bathroom,
                    p.state, p.city, p.district, l.is_chosen AND p.deleted_at IS NULL, CASE WHEN p.deleted_at IS NULL THEN l.highlight_position END,
                    l.is_checked AND p.deleted_at IS NULL AND (l.state, l.city, l.district) = (p.state, p.city, p.district), l.version + 1, now())
              FROM properties.properties p WHERE p.id = l.property_id;
            -- The offers of the catalogue as they are now: one taken out does not show again, nor to who left its audience.
            CALL pg_temp.replace_rows('properties.catalogue_offers', 'EXISTS (SELECT 1 FROM properties.site_listings l WHERE l.property_id = w.property_id)');
            CALL pg_temp.replace_rows('properties.catalogue_audiences', 'w.offer_id IN (SELECT id FROM properties.catalogue_offers)
                AND w.reader_workspace_id IN (SELECT id FROM auth.workspaces)');
            CALL pg_temp.replace_rows('properties.catalogue_accesses', 'w.offer_id IN (SELECT id FROM properties.catalogue_offers)
                AND w.reader_workspace_id IN (SELECT id FROM auth.workspaces)');
            CALL pg_temp.replace_rows('properties.catalogue_offer_photos', 'w.offer_id IN (SELECT id FROM properties.catalogue_offers)
                AND w.photo_id IN (SELECT photo_id FROM properties.site_listing_photos)');
        END IF;
        INSERT INTO properties.code_counters AS t (workspace_id, last_number)
        SELECT w.workspace_id, w.last_number FROM was_properties.code_counters w JOIN auth.workspaces a ON a.id = w.workspace_id
            ON CONFLICT (workspace_id) DO UPDATE SET last_number = greatest(t.last_number, excluded.last_number);
    END IF;
END $$;
-- Sites: all of them as they are now, so that none turned off is on again. An address is never free again: the ones kept
-- as a hash are of accounts that were erased, on either side.
CREATE TEMP TABLE lost_sites (id uuid) ON COMMIT DROP;
DO $$ BEGIN
    IF to_regclass('sites.sites') IS NULL THEN
        RETURN;
    END IF;
    DELETE FROM sites.addresses;
    CALL pg_temp.replace_rows('sites.sites', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('sites.addresses', 'w.site_id IN (SELECT id FROM sites.sites)');
    CALL pg_temp.replace_rows('sites.retired_addresses', 'true', true);
    CALL pg_temp.replace_rows('sites.templates', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    IF to_regclass('was_sites.sites') IS NOT NULL THEN
        INSERT INTO lost_sites SELECT id FROM was_sites.sites w WHERE w.id NOT IN (SELECT id FROM sites.sites);
    END IF;
END $$;
-- The catalogue as it is now, with no count starting over. A request stays with who gave the address, also when the account
-- that asked is lost. Every live one ends: the address of a property may be again the one of the backup, and the owner
-- agreed to show the other.
DO $$ BEGIN
    IF to_regclass('catalogue.address_requests') IS NULL THEN
        RETURN;
    END IF;
    DELETE FROM catalogue.address_openings;
    CALL pg_temp.replace_rows('catalogue.address_requests', 'w.captor_workspace_id IN (SELECT id FROM auth.workspaces)');
    UPDATE catalogue.address_requests
       SET status = CASE status WHEN 'open' THEN 'cancelled' ELSE 'ended' END, end_cause = 'restore', ended_at = now(),
           asker_whatsapp = NULL, version = version + 1
     WHERE status IN ('open', 'released');
    CALL pg_temp.replace_rows('catalogue.address_openings', 'w.request_id IN (SELECT id FROM catalogue.address_requests)');
    CALL pg_temp.replace_rows('catalogue.participants', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('catalogue.readings', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('catalogue.showings', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('catalogue.daily_totals', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
    CALL pg_temp.replace_rows('catalogue.blocks', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
END $$;
-- The packages, whole, also of a property that the backup does not have.
DO $$ BEGIN
    IF to_regclass('properties.departure_packages') IS NULL OR to_regclass('was_properties.departure_packages') IS NULL THEN
        RETURN;
    END IF;
    UPDATE properties.departure_properties SET original_erased_at = NULL
     WHERE property_id IN (SELECT property_id FROM properties_again WHERE comes_from = 'backup');
    DELETE FROM properties.departure_package_people;
    DELETE FROM properties.departure_package_files;
    DELETE FROM properties.departure_package_rentals;
    -- Without it, an original is copied again.
    CALL pg_temp.replace_rows('properties.departure_packages',
        'w.id NOT IN (SELECT package_id FROM properties_again WHERE comes_from <> ''nowhere'')');
    INSERT INTO properties.departure_packages SELECT * FROM property_packages_again;
    CALL pg_temp.replace_rows('properties.departure_package_people', 'w.package_id NOT IN (SELECT package_id FROM properties_again WHERE comes_from <> ''nowhere'')');
    CALL pg_temp.replace_rows('properties.departure_package_files', 'w.package_id NOT IN (SELECT package_id FROM properties_again WHERE comes_from <> ''nowhere'')');
    CALL pg_temp.replace_rows('properties.departure_package_rentals', 'w.package_id NOT IN (SELECT package_id FROM properties_again WHERE comes_from <> ''nowhere'')');
    INSERT INTO properties.departure_package_people SELECT * FROM package_people_of_properties;
    INSERT INTO properties.departure_package_files SELECT * FROM package_files_of_properties;
    INSERT INTO properties.departure_package_rentals SELECT * FROM package_rentals_of_properties;
    CALL pg_temp.replace_rows('properties.arrivals', 'EXISTS (SELECT 1 FROM properties.properties p WHERE p.id = w.property_id)');
    -- The property arrived and does not arrive again: nobody would deliver its photos, and without a line the cleanup
    -- erases them. The ones with nowhere to come from stay, for who enters the property again.
    DELETE FROM properties.departure_package_files f USING properties.departure_packages k
     WHERE k.id = f.package_id AND k.arrived_at IS NOT NULL
       AND NOT EXISTS (SELECT 1 FROM properties.arrivals a WHERE a.package_id = k.id)
       AND NOT EXISTS (SELECT 1 FROM properties_again g WHERE g.package_id = k.id AND g.comes_from = 'nowhere');
    -- Of whom every owner was erased since: it would bring the address that they asked to erase. Who was erased only
    -- because nobody answered does not count, as in was_never_answered: that property still waits.
    CREATE TEMP TABLE erased_people ON COMMIT DROP AS
    SELECT k.contact_id FROM was_customers.departure_packages k
      LEFT JOIN was_customers.arrivals a ON a.package_id = k.id
      LEFT JOIN was_customers.contacts own ON own.id = a.contact_id
      LEFT JOIN was_customers.contacts kept ON kept.id = coalesce(own.merged_into_id, own.id)
     WHERE kept.anonymized_at IS NOT NULL OR (k.erased_at IS NOT NULL AND NOT (
           EXISTS (SELECT 1 FROM was_customers.departure_requests r
                    WHERE r.departure_id = k.departure_id AND r.contact_id = k.contact_id AND r.kind = 'erasure'
                      AND r.block IS NULL AND r.document_id IS NULL AND r.answer = 'expired' AND r.answered_at <= k.erased_at)
           AND NOT EXISTS (SELECT 1 FROM was_customers.departure_requests r
                    WHERE r.departure_id = k.departure_id AND r.contact_id = k.contact_id AND r.kind = 'erasure'
                      AND r.block IS NULL AND r.document_id IS NULL AND r.answer = 'done')
           AND NOT EXISTS (SELECT 1 FROM was_customers.erasure_requests yes
                     JOIN was_customers.departures e ON e.workspace_id = yes.workspace_id AND e.member_id = yes.broker_member_id
                    WHERE e.id = k.departure_id AND yes.contact_id = k.contact_id AND yes.agreed_at IS NOT NULL
                      AND yes.status IN ('open', 'applied') AND yes.block IS NULL AND yes.document_id IS NULL)))
    UNION SELECT contact_id FROM was_customers.departure_requests
     WHERE kind = 'erasure' AND answer = 'done' AND block IS NULL AND document_id IS NULL;
    CREATE TEMP TABLE packages_of_nobody ON COMMIT DROP AS
    SELECT q.package_id AS id FROM properties.departure_package_people q
      JOIN properties.departure_packages k ON k.id = q.package_id
      LEFT JOIN customers.contacts c ON c.id = q.contact_id
     WHERE q.role = 'owner' AND k.content IS NOT NULL
     GROUP BY q.package_id
    HAVING bool_and(EXISTS (SELECT 1 FROM erased_people e WHERE e.contact_id IN (q.contact_id, c.merged_into_id)));
    UPDATE properties.departure_packages SET content = NULL, erased_at = now() WHERE id IN (SELECT id FROM packages_of_nobody);
    DELETE FROM properties.departure_package_people WHERE package_id IN (SELECT id FROM packages_of_nobody);
    DELETE FROM property_files_again WHERE id IN (
        SELECT id FROM properties.departure_package_files WHERE package_id IN (SELECT id FROM packages_of_nobody));
    DELETE FROM properties.departure_package_files WHERE package_id IN (SELECT id FROM packages_of_nobody);
    DELETE FROM properties.departure_package_rentals WHERE package_id IN (SELECT id FROM packages_of_nobody);
END $$;
-- Also when the version of the backup has properties and no rentals.
DO $$ BEGIN
    IF to_regclass('was_properties.rentals') IS NULL THEN
        RETURN;
    END IF;
    IF to_regclass('properties.rentals') IS NULL THEN
        INSERT INTO lost_rentals SELECT w.id FROM was_properties.rentals w;
    ELSE
        INSERT INTO lost_rentals SELECT w.id FROM was_properties.rentals w WHERE NOT EXISTS (SELECT 1 FROM properties.rentals r WHERE r.id = w.id);
    END IF;
    -- With the ones merged after the backup, who are back.
    INSERT INTO lost_rental_parties
    SELECT DISTINCT c.id FROM was_properties.rental_parties w JOIN lost_rentals l ON l.id = w.rental_id
      JOIN customers.contacts c ON c.id = w.contact_id OR c.id IN (SELECT u.merged_id FROM undone_merges u WHERE u.kept_id = w.contact_id);
    IF to_regclass('was_properties.rental_months') IS NULL THEN
        RETURN;
    END IF;
    INSERT INTO lost_paid_rentals
    SELECT DISTINCT w.rental_id FROM was_properties.rental_month_records w JOIN lost_rentals l ON l.id = w.rental_id WHERE w.removed_at IS NULL;
    -- Also who received a transfer and left the contract.
    INSERT INTO lost_rental_parties
    SELECT DISTINCT c.id FROM was_properties.rental_month_records w JOIN lost_rentals l ON l.id = w.rental_id
      JOIN customers.contacts c ON c.id = w.contact_id OR c.id IN (SELECT u.merged_id FROM undone_merges u WHERE u.kept_id = w.contact_id)
     WHERE c.id NOT IN (SELECT id FROM lost_rental_parties);
END $$;

-- History, and nothing already sent goes out again.
INSERT INTO audit.records
SELECT w.* FROM was_audit.records w JOIN auth.workspaces a ON a.id = w.workspace_id ON CONFLICT DO NOTHING;
CALL pg_temp.copy_rows('kernel.outbox', '{workspace_id,event_type,payload}');
CALL pg_temp.replace_rows('customers.site_lead_notices', 'w.workspace_id IN (SELECT id FROM auth.workspaces)');
-- The months of the rentals are the ones of today and the finance is the one of the backup, so every review is looked at
-- again: one that is not there waits for a person, and a confirmed one with another amount becomes a pending issue. A
-- version without the reviews leaves them in the queue.
DO $$ BEGIN
    IF to_regclass('was_finance.rental_fees') IS NULL THEN
        RETURN;
    END IF;
    INSERT INTO kernel.outbox (id, workspace_id, event_type, payload, occurred_at)
    SELECT gen_random_uuid(), again.workspace_id, 'rental.fee_recorded', again.payload, now()
      FROM (SELECT workspace_id, jsonb_build_object('record_id', record_id, 'rental_id', rental_id, 'property_id', property_id) AS payload
              FROM was_finance.rental_fees
             UNION
            SELECT workspace_id, payload FROM was_kernel.outbox WHERE event_type = 'rental.fee_recorded' AND processed_at IS NULL) again
      JOIN auth.workspaces a ON a.id = again.workspace_id;
END $$;
DELETE FROM auth.notices t WHERE NOT EXISTS (SELECT 1 FROM was_auth.notices w WHERE w.id = t.id);
CALL pg_temp.copy_rows('finance.charge_emails', '{workspace_id,user_id,day}');
INSERT INTO finance.charge_emails
SELECT w.* FROM was_finance.charge_emails w
  JOIN auth.workspaces a ON a.id = w.workspace_id JOIN auth.users u ON u.id = w.user_id ON CONFLICT DO NOTHING;

-- What could not be brought back, to be handled by hand.
SELECT 'person signed up after the backup' AS lost, w.id FROM was_auth.users w
 WHERE w.email_verified_at IS NOT NULL AND w.deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM auth.users t WHERE t.id = w.id)
UNION ALL
SELECT 'account created after the backup', w.id FROM was_auth.workspaces w
 WHERE NOT EXISTS (SELECT 1 FROM auth.workspaces t WHERE t.id = w.id)
UNION ALL
SELECT 'membership to invite again', w.id FROM was_auth.members w
 WHERE w.deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM auth.members t WHERE t.id = w.id)
UNION ALL
SELECT 'rule accepted by a membership that was lost', w.id FROM was_auth.rule_acceptances w
 WHERE NOT EXISTS (SELECT 1 FROM auth.rule_acceptances t WHERE t.id = w.id)
UNION ALL
SELECT 'form created after the backup', w.id FROM was_customers.lead_forms w
 WHERE NOT EXISTS (SELECT 1 FROM customers.lead_forms t WHERE t.id = w.id)
UNION ALL
SELECT 'written request to erase a person, check that the file is there', w.id FROM was_customers.erasure_requests w
 WHERE w.attachment_key IS NOT NULL
UNION ALL
SELECT 'customer of a broker who left, created after the backup', w.contact_id FROM was_customers.departure_contacts w
 WHERE NOT EXISTS (SELECT 1 FROM customers.contacts t WHERE t.id = w.contact_id)
UNION ALL
SELECT 'deal of a broker who left, created after the backup', w.deal_id FROM was_customers.departure_deals w
 WHERE NOT EXISTS (SELECT 1 FROM customers.deals t WHERE t.id = w.deal_id)
UNION ALL
SELECT 'file of a broker who left, sent after the backup', w.document_id FROM was_customers.departure_files w
 WHERE NOT EXISTS (SELECT 1 FROM customers.contact_documents t WHERE t.id = w.document_id)
UNION ALL
SELECT 'customer who arrived in an individual account and has nowhere to come from', contact_id FROM by_the_term WHERE comes_from = 'nowhere'
UNION ALL
SELECT 'file of a customer who arrives again, to put back', id FROM files_again
UNION ALL
SELECT 'customer edited after the backup', id FROM edited_contacts
UNION ALL
SELECT 'customer of a membership that was lost', t.id FROM customers.contacts t
 WHERE t.deleted_at IS NULL AND EXISTS (
    SELECT 1 FROM unnest(ARRAY[t.owner_member_id, t.assignee_member_id]) member
     WHERE member IS NOT NULL AND NOT EXISTS (SELECT 1 FROM auth.members m WHERE m.id = member))
UNION ALL
SELECT DISTINCT 'person taken out of a deal after the backup', t.deal_id FROM customers.deal_parties t
  JOIN customers.deals d ON d.id = t.deal_id JOIN customers.contacts c ON c.id = t.contact_id
  JOIN was_customers.contacts wc ON wc.id = c.id
 WHERE d.deleted_at IS NULL AND c.deleted_at IS NULL AND wc.merged_into_id IS NULL AND NOT EXISTS (
    SELECT 1 FROM was_customers.deal_parties w WHERE w.deal_id = t.deal_id AND w.contact_id = t.contact_id)
UNION ALL
SELECT 'held deal closed after the backup', w.deal_id FROM was_customers.departure_deals w
  JOIN was_customers.deals wd ON wd.id = w.deal_id JOIN customers.deals d ON d.id = w.deal_id
 WHERE w.status = 'closed' AND wd.closing_id IS NOT NULL AND d.closing_id IS NULL
UNION ALL
SELECT 'deal left without anyone', d.id FROM customers.deals d
 WHERE d.deleted_at IS NULL AND NOT EXISTS (SELECT 1 FROM customers.deal_parties p WHERE p.deal_id = d.id)
UNION ALL
SELECT 'property left without an owner', id FROM ownerless_properties
UNION ALL
SELECT DISTINCT 'customer kept as an owner because a merge was undone', contact_id FROM kept_owners WHERE was_merged
UNION ALL
-- Every one. The version of the backup may not have the id of a closing.
SELECT 'deal closed after the backup', t.id FROM customers.deals t JOIN was_customers.deals w ON w.id = t.id
 WHERE w.closed_on IS NOT NULL AND t.deleted_at IS NULL AND (t.closed_on IS DISTINCT FROM w.closed_on
    OR (to_jsonb(t) ? 'closing_id' AND to_jsonb(t) ->> 'closing_id' IS DISTINCT FROM w.closing_id::text))
UNION ALL
-- Either of the versions may not have the partner of a commission.
SELECT 'commission with a partner taken out or changed after the backup', t.id
  FROM finance.commissions t JOIN was_finance.commissions w ON w.id = t.id
 WHERE to_jsonb(t) ->> 'partner_name' IS NOT NULL
   AND (to_jsonb(w) ->> 'partner_name', to_jsonb(w) ->> 'partner_creci', to_jsonb(w) ->> 'partner_creci_state')
    IS DISTINCT FROM (to_jsonb(t) ->> 'partner_name', to_jsonb(t) ->> 'partner_creci', to_jsonb(t) ->> 'partner_creci_state')
UNION ALL
SELECT 'authorization left without who gave it', id FROM signerless_authorizations
UNION ALL
SELECT 'property to check who owns it', id FROM guessed_owners
UNION ALL
SELECT 'property of a broker whose membership was lost', id FROM brokerless_properties
UNION ALL
SELECT 'authorization to check who gave it', id FROM guessed_signers
UNION ALL
SELECT 'rental that was lost', id FROM lost_rentals
UNION ALL
SELECT 'rental that was lost, with payments recorded', id FROM lost_paid_rentals
UNION ALL
SELECT 'customer of a rental that was lost, not to anonymize', id FROM lost_rental_parties
UNION ALL
SELECT 'rental with a transfer left without who received it', id FROM receiverless_rentals
UNION ALL
SELECT 'rental with a transfer to check who received it', id FROM guessed_transfers
UNION ALL
SELECT 'customer who may have received a transfer, not to anonymize, export or merge', id FROM guessed_receivers
UNION ALL
SELECT 'rental left without somebody', id FROM partyless_rentals
UNION ALL
SELECT 'rental to check who is in it', id FROM guessed_rentals
UNION ALL
SELECT 'property only for sale with a rental in force', id FROM sale_only_rentals
UNION ALL
SELECT 'development that was lost', id FROM lost_developments
UNION ALL
SELECT 'unit of a development that was lost', id FROM lost_units
UNION ALL
SELECT 'property that arrived in an individual account and has nowhere to come from', property_id FROM properties_again WHERE comes_from = 'nowhere'
UNION ALL
SELECT 'file of a property that arrives again, to put back', id FROM property_files_again
UNION ALL
SELECT 'property of a broker who left, registered after the backup and not copied', id FROM uncopied_properties
UNION ALL
SELECT 'site that was lost, whose addresses are to be reserved', id FROM lost_sites;

-- The requests of a customer, with what it takes to ask again: every one to erase, and the lost ones to change
-- who brought the customer. No name, document or reason: this list is read on the screen of the server.
CREATE TEMP TABLE kept_requests (id uuid) ON COMMIT DROP;
DO $$ BEGIN
    IF to_regclass('customers.erasure_requests') IS NOT NULL THEN
        INSERT INTO kept_requests SELECT id FROM customers.erasure_requests;
    END IF;
    IF to_regclass('customers.ownership_requests') IS NOT NULL THEN
        INSERT INTO kept_requests SELECT id FROM customers.ownership_requests;
    END IF;
END $$;
SELECT 'erase ' || CASE w.target WHEN 'contact' THEN 'the customer' WHEN 'block' THEN w.block ELSE 'file ' || w.document_id END AS request,
       CASE WHEN w.id IN (SELECT id FROM kept_requests) THEN 'kept' ELSE 'lost' END AS result, w.status,
       CASE WHEN w.attachment_key IS NULL THEN 'no' ELSE 'yes' END AS written_request,
       w.workspace_id AS account, w.contact_id AS customer, w.requested_by_member_id AS asked_by, w.created_at AS asked_at
  FROM was_customers.erasure_requests w
UNION ALL
SELECT CASE WHEN w.to_member_id IS NULL THEN 'customer to the agency' ELSE 'customer to broker ' || w.to_member_id END,
       'lost', w.status, 'no', w.workspace_id, w.contact_id, w.requested_by_member_id, w.created_at
  FROM was_customers.ownership_requests w WHERE w.id NOT IN (SELECT id FROM kept_requests)
 ORDER BY account, customer, asked_at, request;

DROP SCHEMA was_auth, was_audit, was_customers, was_finance, was_kernel, was_assistant, was_dashboards, was_properties, was_sites, was_catalogue CASCADE;
DROP SERVER was CASCADE;
DROP EXTENSION postgres_fdw;
COMMIT;
