-- Used only by suspend-account.md, as the owner of the tables. Checked by backend/app/src/tests/suspended_accounts.rs.
-- One transaction: if anything fails, nothing is applied. The preview has ROLLBACK in the last line.
-- The login never closes here: that is erase-account.sql, which takes auth.users.deleted_at for who asked to leave.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE asked ON COMMIT DROP AS SELECT :'step'::text AS step, :'account'::uuid AS account;

DO $$ DECLARE
    request asked%ROWTYPE;
    found_kind text;
    was_suspended boolean;
BEGIN
    SELECT * INTO STRICT request FROM asked;
    IF request.step NOT IN ('suspend', 'lift') THEN
        RAISE EXCEPTION 'nothing changed: the step is suspend or lift';
    END IF;
    SELECT kind, suspended_at IS NOT NULL INTO found_kind, was_suspended
      FROM auth.workspaces WHERE id = request.account AND deleted_at IS NULL FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'nothing changed: no account has this id, or it was already erased';
    END IF;
    -- Its brokers could not start to leave, which needs the account open.
    IF request.step = 'suspend' AND found_kind <> 'individual' THEN
        RAISE EXCEPTION 'nothing changed: only an individual account can be suspended';
    END IF;
    IF was_suspended = (request.step = 'suspend') THEN
        RAISE EXCEPTION 'nothing changed: the account is % suspended',
            CASE WHEN was_suspended THEN 'already' ELSE 'not' END;
    END IF;
    UPDATE auth.workspaces SET updated_at = now(), suspended_at = CASE WHEN request.step = 'suspend' THEN now() END
     WHERE id = request.account;
END $$;

SELECT w.id AS account, w.suspended_at,
       (SELECT count(*) FROM auth.members m WHERE m.workspace_id = w.id AND m.deleted_at IS NULL) AS people,
       count(r.id) AS open_requests_to_erase, min(coalesce(r.attach_until, r.contest_until)) AS nearest_term
  FROM auth.workspaces w JOIN asked ON asked.account = w.id
  LEFT JOIN customers.erasure_requests r ON r.workspace_id = w.id AND r.status = 'open'
 GROUP BY w.id;
COMMIT;
