SET LOCAL lock_timeout = '3s';

-- The list of the catalogue is of one city, of all accounts.
CREATE INDEX site_listings_place_idx ON properties.site_listings (state, properties.search_key(city));
ALTER TABLE properties.site_listing_photos
    ADD CONSTRAINT site_listing_photos_of_property_unique UNIQUE (workspace_id, property_id, photo_id);

-- A property offered to the other brokers of the catalogue. It shows the copy of `site_listings`, on the site or not.
-- Without a cascade from the copy: who erases it closes the offer first, and says so to who asked for the address.
CREATE TABLE properties.catalogue_offers (
    id UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    property_id UUID NOT NULL UNIQUE,
    audience TEXT NOT NULL CHECK (audience IN ('everyone', 'chosen')),
    -- The authorization, and its signed file, that the captor said to cover other brokers. Another one asks again.
    partners_authorization_id UUID NOT NULL,
    partners_file_key TEXT NOT NULL,
    partners_confirmed_at TIMESTAMPTZ NOT NULL,
    partners_confirmed_by_member_id UUID NOT NULL,
    -- Written only by a script of docs/ops.
    held_at TIMESTAMPTZ,
    offered_at TIMESTAMPTZ NOT NULL,
    offered_by_member_id UUID NOT NULL,
    -- The hour of the backup of a plain restore. The API only empties it, when the captor confirms the offer.
    restored_from TIMESTAMPTZ,
    version BIGINT NOT NULL CHECK (version > 0),
    UNIQUE (workspace_id, id),
    UNIQUE (workspace_id, property_id, id),
    FOREIGN KEY (workspace_id, property_id) REFERENCES properties.site_listings (workspace_id, property_id)
);

-- In these three, `workspace_id` is the captor.
CREATE TABLE properties.catalogue_audiences (
    offer_id UUID NOT NULL,
    workspace_id UUID NOT NULL,
    reader_workspace_id UUID NOT NULL,
    PRIMARY KEY (offer_id, reader_workspace_id),
    CONSTRAINT catalogue_audiences_two_accounts CHECK (reader_workspace_id <> workspace_id),
    FOREIGN KEY (workspace_id, offer_id) REFERENCES properties.catalogue_offers (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX catalogue_audiences_reader_idx ON properties.catalogue_audiences (reader_workspace_id);

-- One line for each account that asked for the address. A request with an old number never opens it.
CREATE TABLE properties.catalogue_accesses (
    offer_id UUID NOT NULL,
    workspace_id UUID NOT NULL,
    reader_workspace_id UUID NOT NULL,
    epoch BIGINT NOT NULL CHECK (epoch >= 0),
    epoch_cause TEXT CHECK (epoch_cause IN ('authorization_or_owner', 'address', 'audience', 'offer_closed')),
    PRIMARY KEY (offer_id, reader_workspace_id),
    CONSTRAINT catalogue_accesses_two_accounts CHECK (reader_workspace_id <> workspace_id),
    CONSTRAINT catalogue_accesses_raised_has_cause CHECK ((epoch > 0) = (epoch_cause IS NOT NULL)),
    FOREIGN KEY (workspace_id, offer_id) REFERENCES properties.catalogue_offers (workspace_id, id) ON DELETE CASCADE
);

CREATE INDEX catalogue_accesses_reader_idx ON properties.catalogue_accesses (reader_workspace_id);

-- The name of a photo in the catalogue, never the one of the site. The two keys take the property, so a photo of another
-- one, or of another account, never enters an offer.
CREATE TABLE properties.catalogue_offer_photos (
    catalogue_key UUID PRIMARY KEY,
    workspace_id UUID NOT NULL,
    offer_id UUID NOT NULL,
    property_id UUID NOT NULL,
    photo_id UUID NOT NULL,
    UNIQUE (offer_id, photo_id),
    CONSTRAINT catalogue_offer_photos_of_offer FOREIGN KEY (workspace_id, property_id, offer_id)
        REFERENCES properties.catalogue_offers (workspace_id, property_id, id) ON DELETE CASCADE,
    CONSTRAINT catalogue_offer_photos_of_copy FOREIGN KEY (workspace_id, property_id, photo_id)
        REFERENCES properties.site_listing_photos (workspace_id, property_id, photo_id) ON DELETE CASCADE
);

CREATE INDEX catalogue_offer_photos_photo_idx ON properties.catalogue_offer_photos (photo_id);
