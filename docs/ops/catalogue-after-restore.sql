-- Used only by backup.md, "Restore", as the owner of the tables. Checked by backend/app/src/tests/catalogue_operation.rs.
-- The copy brings back who saw each offer, the addresses released and the offers taken out since: all of it comes back
-- shut. It reads nothing of the old database. One transaction, and `CHECKED` only after it was kept.
BEGIN;
SET LOCAL lock_timeout = '10s';
CREATE TEMP TABLE shut ON COMMIT DROP AS SELECT :'copy'::timestamptz AS copy, NULL::text AS what_changed;

DO $$ DECLARE
    copied_at timestamptz;
    found_tables int := num_nonnulls(to_regclass('catalogue.address_requests'), to_regclass('properties.catalogue_offers'));
    cancelled bigint;
    ended bigint;
    waiting bigint;
BEGIN
    SELECT copy INTO STRICT copied_at FROM shut;
    IF copied_at IS NULL OR copied_at > now() THEN
        RAISE EXCEPTION 'nothing changed: the day and time of the copy are missing or in the future';
    END IF;
    -- After the site opens, it would take out again what each captor already confirmed.
    IF EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND usename = 'imobflix_app') THEN
        RAISE EXCEPTION 'nothing changed: the API is connected, and this is only for before the site opens';
    END IF;
    IF found_tables = 0 THEN
        UPDATE shut SET what_changed = 'the copy is from before the catalogue: nothing to shut';
        RETURN;
    ELSIF found_tables = 1 THEN
        RAISE EXCEPTION 'nothing changed: the copy has only a part of the catalogue';
    END IF;

    SELECT count(*) FILTER (WHERE status = 'open'), count(*) FILTER (WHERE status = 'released')
      INTO cancelled, ended FROM catalogue.address_requests;
    UPDATE catalogue.address_requests
       SET status = CASE status WHEN 'open' THEN 'cancelled' ELSE 'ended' END, end_cause = 'restore', ended_at = now(),
           asker_whatsapp = NULL, version = version + 1
     WHERE status IN ('open', 'released');
    UPDATE properties.catalogue_offers SET restored_from = copied_at, version = version + 1
     WHERE restored_from IS DISTINCT FROM copied_at;
    -- An address released before this opens for nobody, even if its request had been forgotten above.
    UPDATE auth.workspaces SET access_epoch = access_epoch + 1;

    IF EXISTS (SELECT 1 FROM catalogue.address_requests WHERE status IN ('open', 'released'))
       OR EXISTS (SELECT 1 FROM properties.catalogue_offers WHERE restored_from IS NULL) THEN
        RAISE EXCEPTION 'nothing changed: something of the catalogue would still be open';
    END IF;
    SELECT count(*) INTO waiting FROM properties.catalogue_offers;
    UPDATE shut SET what_changed = format('offers that wait for their captor: %s, requests cancelled: %s, addresses ended: %s',
                                          waiting, cancelled, ended);
END $$;

SELECT what_changed FROM shut;
COMMIT;
\echo CHECKED
