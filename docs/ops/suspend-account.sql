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
    -- The number ends the addresses of the catalogue released to the account and by it, also after the suspension is lifted.
    UPDATE auth.workspaces SET updated_at = now(), suspended_at = CASE WHEN request.step = 'suspend' THEN now() END,
           access_epoch = access_epoch + CASE WHEN request.step = 'suspend' THEN 1 ELSE 0 END
     WHERE id = request.account;
END $$;

SELECT w.id AS account, w.suspended_at,
       (SELECT count(*) FROM auth.members m WHERE m.workspace_id = w.id AND m.deleted_at IS NULL) AS people,
       count(r.is_open) AS open_requests_to_erase, min(r.last_day) AS nearest_term
  FROM auth.workspaces w JOIN asked ON asked.account = w.id
  LEFT JOIN LATERAL (
       SELECT true AS is_open, coalesce(attach_until, contest_until) AS last_day
         FROM customers.erasure_requests WHERE workspace_id = w.id AND status = 'open'
       UNION ALL
       -- Of the customers who left an agency with the owner: the day is the one of the page of the departure, and who
       -- already arrived has none. One that can only be answered when a hold ends is not counted.
       SELECT true, CASE WHEN p.arrived_at IS NULL THEN
                  least(greatest(q.answer_until, coalesce((q.told_at AT TIME ZONE 'America/Sao_Paulo')::date,
                                                          (now() AT TIME ZONE 'America/Sao_Paulo')::date) + 3),
                        coalesce(q.answer_at_most, q.answer_until + 5)) END
         FROM customers.departure_requests q JOIN customers.departures d ON d.id = q.departure_id
         LEFT JOIN customers.departure_packages p ON p.departure_id = q.departure_id AND p.contact_id = q.contact_id
        WHERE q.kind = 'erasure' AND q.answer IS NULL AND NOT q.waits_for_hold
          AND d.user_id IN (SELECT m.user_id FROM auth.members m WHERE m.workspace_id = w.id AND m.role = 'owner')
  ) r ON true
 GROUP BY w.id;
COMMIT;
