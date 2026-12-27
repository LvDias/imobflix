SET LOCAL lock_timeout = '3s';
-- What the broker copies to each place where a property is announced by hand. Never the text of the site.
CREATE TABLE properties.ad_texts (
    property_id UUID NOT NULL,
    workspace_id UUID NOT NULL,
    channel TEXT NOT NULL CHECK (channel IN ('portal', 'instagram', 'whatsapp')),
    -- Without one, it was removed: the version stays, so that the next one never has a number that an open form read.
    body TEXT CHECK (char_length(body) BETWEEN 1 AND 4096),
    -- Of the data of the property that the person read when they saved it.
    source_hash TEXT NOT NULL CHECK (source_hash ~ '^[0-9a-f]{64}$'),
    version BIGINT NOT NULL CHECK (version > 0),
    PRIMARY KEY (property_id, channel),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.properties (workspace_id, id)
);
