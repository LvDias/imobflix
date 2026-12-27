-- Used only by catalogue-hold.md, as the owner of the tables. Checked by backend/app/src/tests/catalogue_operation.rs.
-- One transaction, and `APPLIED` only after it was kept. A step that was already done changes nothing and is no error.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE asked ON COMMIT DROP AS
SELECT :'step'::text AS step, :'offer'::uuid AS offer, NULL::uuid AS property, NULL::text AS what_changed;

DO $$ DECLARE
    request asked%ROWTYPE;
    is_removed boolean;
    was_held boolean;
BEGIN
    UPDATE asked a SET property = o.property_id FROM properties.catalogue_offers o WHERE o.id = a.offer;
    SELECT * INTO STRICT request FROM asked;
    IF request.step NOT IN ('hold', 'lift') THEN
        RAISE EXCEPTION 'nothing changed: the step is hold or lift';
    END IF;
    -- In the order of ADR 0004. The captor may be removing or restoring the property now.
    SELECT deleted_at IS NOT NULL INTO is_removed FROM properties.properties WHERE id = request.property FOR UPDATE;
    PERFORM 1 FROM properties.site_listings WHERE property_id = request.property FOR UPDATE;
    SELECT held_at IS NOT NULL INTO was_held FROM properties.catalogue_offers WHERE id = request.offer FOR UPDATE;
    IF NOT FOUND THEN
        IF request.step = 'lift' THEN
            UPDATE asked SET what_changed = 'nothing: no offer has this id';
            RETURN;
        END IF;
        RAISE EXCEPTION 'nothing changed: no offer has this id, or it was taken out of the catalogue';
    END IF;
    IF was_held = (request.step = 'hold') THEN
        UPDATE asked SET what_changed = CASE WHEN was_held THEN 'nothing: it was already held' ELSE 'nothing: it was not held' END;
    ELSIF request.step = 'lift' AND is_removed THEN
        -- Removing the property left them only for the hold, and already said that the offer closed.
        DELETE FROM properties.catalogue_offers WHERE id = request.offer;
        DELETE FROM properties.site_listings WHERE property_id = request.property;
        UPDATE asked SET what_changed = 'let go now, and closed: its property was removed';
    ELSE
        UPDATE properties.catalogue_offers
           SET held_at = CASE WHEN request.step = 'hold' THEN now() END, version = version + 1 WHERE id = request.offer;
        UPDATE asked SET what_changed = CASE request.step WHEN 'hold' THEN 'held now' ELSE 'let go now' END;
    END IF;
END $$;

SELECT a.offer, p.code_number AS code, a.property, p.workspace_id AS account, a.what_changed, o.held_at
  FROM asked a LEFT JOIN properties.properties p ON p.id = a.property LEFT JOIN properties.catalogue_offers o ON o.id = a.offer;
COMMIT;
\echo APPLIED
