-- Used only by erase-account.md, as the owner of the tables. Checked by backend/app/src/tests/account_closure.rs.
-- One transaction: if anything fails, nothing is applied. With ROLLBACK in the last line it is the preview.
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
    blocks text[] := '{}';
    members uuid[];
    forms uuid[];
    changed bigint;
BEGIN
    SELECT * INTO STRICT request FROM asked;

    IF request.step = 'close' THEN
        PERFORM 1 FROM auth.users WHERE id = request.person AND deleted_at IS NULL FOR UPDATE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'nothing changed: nobody has this id, or the account is already closed';
        END IF;
        SELECT m.workspace_id INTO account FROM auth.members m JOIN auth.workspaces w ON w.id = m.workspace_id
         WHERE m.user_id = request.person AND m.role = 'owner' AND m.kind = 'individual'
           AND m.deleted_at IS NULL AND w.deleted_at IS NULL;
        IF account IS NULL THEN
            blocks := blocks || 'the person has no individual account of their own'::text;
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
        INSERT INTO done VALUES ('other people who lose the account', cardinality(members) - 1);

        UPDATE auth.users SET deleted_at = now(), updated_at = now() WHERE id = request.person;
        UPDATE auth.sessions SET ended_at = now() WHERE user_id = request.person AND ended_at IS NULL;
        GET DIAGNOSTICS changed = ROW_COUNT;
        INSERT INTO done VALUES ('sessions ended', changed);

        WITH closed AS (
            UPDATE customers.lead_forms SET is_active = false, version = version + 1, updated_at = now()
             WHERE workspace_id = account AND is_active RETURNING id
        ) SELECT coalesce(array_agg(id), '{}') INTO forms FROM closed;
        INSERT INTO done VALUES ('forms turned off', cardinality(forms));

        INSERT INTO done SELECT 'accounts of others the person takes part in, left as they are', count(*)
          FROM auth.members WHERE user_id = request.person AND workspace_id <> account AND deleted_at IS NULL;
        INSERT INTO auth.account_closures (id, workspace_id, user_id, asked_at, erase_from, member_ids, form_ids)
        VALUES (gen_random_uuid(), account, request.person, request.asked_at,
                request.asked_at + interval '30 days', members, forms);

    ELSIF request.step = 'reopen' THEN
        SELECT * INTO closure FROM auth.account_closures
         WHERE user_id = request.person AND withdrawn_at IS NULL AND erased_at IS NULL FOR UPDATE;
        IF NOT FOUND THEN
            RAISE EXCEPTION 'nothing changed: this person has no account waiting to be erased';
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

    ELSE
        RAISE EXCEPTION 'nothing changed: the step is close or reopen';
    END IF;
END $$;

SELECT what, how_many FROM done;
SELECT c.workspace_id AS account, c.user_id AS person, c.asked_at, c.erase_from, c.withdrawn_at
  FROM auth.account_closures c JOIN asked ON asked.person = c.user_id ORDER BY c.asked_at DESC LIMIT 1;
COMMIT;
