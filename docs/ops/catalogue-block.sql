-- Used only by catalogue-block.md, as the owner of the tables. Checked by backend/app/src/tests/catalogue_operation.rs.
-- One transaction, and `APPLIED` only after it was kept. A step that was already done changes nothing and is no error.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE asked ON COMMIT DROP AS
SELECT :'step'::text AS step, :'account'::uuid AS account, NULL::text AS what_changed;

DO $$ DECLARE
    request asked%ROWTYPE;
    found_kind text;
    changed bigint;
BEGIN
    SELECT * INTO STRICT request FROM asked;
    IF request.step NOT IN ('block', 'lift') THEN
        RAISE EXCEPTION 'nothing changed: the step is block or lift';
    END IF;
    SELECT kind INTO found_kind FROM auth.workspaces WHERE id = request.account AND deleted_at IS NULL FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'nothing changed: no account has this id, or it was already erased';
    END IF;
    IF found_kind <> 'individual' THEN
        RAISE EXCEPTION 'nothing changed: only an individual account takes part in the catalogue, and this one is of the kind %', found_kind;
    END IF;
    IF request.step = 'block' THEN
        INSERT INTO catalogue.blocks (workspace_id, blocked_at) VALUES (request.account, now()) ON CONFLICT DO NOTHING;
        GET DIAGNOSTICS changed = ROW_COUNT;
        -- The number ends the addresses released to the account and by it, also after the block is lifted.
        UPDATE auth.workspaces SET access_epoch = access_epoch + 1 WHERE id = request.account AND changed = 1;
        UPDATE asked SET what_changed = CASE changed WHEN 1 THEN 'blocked now' ELSE 'nothing: it was already blocked' END;
    ELSE
        DELETE FROM catalogue.blocks WHERE workspace_id = request.account;
        GET DIAGNOSTICS changed = ROW_COUNT;
        UPDATE asked SET what_changed = CASE changed WHEN 1 THEN 'lifted now' ELSE 'nothing: it was not blocked' END;
    END IF;
END $$;

SELECT a.account, w.kind,
       (SELECT string_agg(u.email, ', ') FROM auth.members m JOIN auth.users u ON u.id = m.user_id
         WHERE m.workspace_id = a.account AND m.role = 'owner' AND m.deleted_at IS NULL) AS owner,
       (SELECT count(*) FROM properties.catalogue_offers o WHERE o.workspace_id = a.account) AS offers,
       r.open_requests, r.released_addresses, a.what_changed, b.blocked_at
  FROM asked a JOIN auth.workspaces w ON w.id = a.account LEFT JOIN catalogue.blocks b ON b.workspace_id = a.account
  CROSS JOIN LATERAL (
       SELECT count(*) FILTER (WHERE status = 'open') AS open_requests, count(*) FILTER (WHERE status = 'released') AS released_addresses
         FROM catalogue.address_requests WHERE a.account IN (captor_workspace_id, asker_workspace_id)) r;
COMMIT;
\echo APPLIED
