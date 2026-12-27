-- Used only by catalogue-hold.md, as the owner of the tables. Checked by backend/app/src/tests/catalogue_operation.rs.
-- One transaction, and `APPLIED` only after it was kept. A step that was already done changes nothing and is no error.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE asked ON COMMIT DROP AS
SELECT :'step'::text AS step, :'offer'::uuid AS offer, NULL::text AS what_changed;

DO $$ DECLARE
    request asked%ROWTYPE;
    was_held boolean;
BEGIN
    SELECT * INTO STRICT request FROM asked;
    IF request.step NOT IN ('hold', 'lift') THEN
        RAISE EXCEPTION 'nothing changed: the step is hold or lift';
    END IF;
    SELECT held_at IS NOT NULL INTO was_held FROM properties.catalogue_offers WHERE id = request.offer FOR UPDATE;
    IF NOT FOUND THEN
        RAISE EXCEPTION 'nothing changed: no offer has this id, or it was taken out of the catalogue';
    END IF;
    IF was_held = (request.step = 'hold') THEN
        UPDATE asked SET what_changed = CASE WHEN was_held THEN 'nothing: it was already held' ELSE 'nothing: it was not held' END;
        RETURN;
    END IF;
    UPDATE properties.catalogue_offers
       SET held_at = CASE WHEN request.step = 'hold' THEN now() END, version = version + 1 WHERE id = request.offer;
    UPDATE asked SET what_changed = CASE request.step WHEN 'hold' THEN 'held now' ELSE 'let go now' END;
END $$;

SELECT a.offer, a.what_changed, o.held_at, o.workspace_id AS account, o.property_id AS property
  FROM asked a JOIN properties.catalogue_offers o ON o.id = a.offer;
COMMIT;
\echo APPLIED
