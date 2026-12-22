CREATE FUNCTION finance.search_key(value TEXT) RETURNS TEXT
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN btrim(regexp_replace(lower(regexp_replace(normalize(value, NFKD), '[\u0300-\u036f]', '', 'g')), '\s+', ' ', 'g'));

ALTER TABLE finance.entries
    ADD COLUMN search_text TEXT NOT NULL GENERATED ALWAYS AS
        (finance.search_key(description) || chr(10) || coalesce(finance.search_key(note), '')) STORED;

CREATE INDEX entries_transfer_idx ON finance.entries (transfer_id)
    WHERE transfer_id IS NOT NULL;
CREATE INDEX entries_installment_series_idx ON finance.entries (installment_series_id)
    WHERE installment_series_id IS NOT NULL;
