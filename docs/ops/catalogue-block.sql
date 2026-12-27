-- Used only by catalogue-block.md, as the owner of the tables. Checked by backend/app/src/tests/catalogue_operation.rs.
-- One transaction, and `APPLIED` only after it was kept. A step that was already done changes nothing and is no error.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE asked ON COMMIT DROP AS
SELECT :'step'::text AS step, :'account'::uuid AS account, NULL::text AS what_changed;

DO $$ DECLARE
    request asked%ROWTYPE;
    changed bigint;
BEGIN
    SELECT * INTO STRICT request FROM asked;
    IF request.step NOT IN ('block', 'lift') THEN
        RAISE EXCEPTION 'nothing changed: the step is block or lift';
    END IF;
    PERFORM 1 FROM auth.workspaces WHERE id = request.account AND deleted_at IS NULL FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'nothing changed: no account has this id, or it was already erased';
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

SELECT a.account, a.what_changed, b.blocked_at,
       (SELECT count(*) FROM properties.catalogue_offers o WHERE o.workspace_id = a.account) AS offers
  FROM asked a LEFT JOIN catalogue.blocks b ON b.workspace_id = a.account;
COMMIT;
\echo APPLIED
