use super::postgres_property_repository::current_authorization;

/// The rule of the catalogue, in the only place it is written. `o` is the offer, `l` the copy of the property and `p` the
/// property, which only says whether it is there. `$1` is the reader, `$2` the captors who take part and `$3` the day of
/// the account. `gate.holds` has every reason for it to be out, in the order of the screen: with none, it is shown. So no
/// condition of a reason may be null for a value that is missing.
fn joined() -> String {
    format!(
        "FROM properties.catalogue_offers o \
         JOIN properties.site_listings l ON l.workspace_id = o.workspace_id AND l.property_id = o.property_id \
         JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         LEFT JOIN LATERAL ({}) current ON true \
         CROSS JOIN LATERAL (SELECT array_remove(ARRAY[ \
           CASE WHEN o.restored_from IS NOT NULL THEN 'restored' END, \
           CASE WHEN p.status NOT IN ('available', 'reserved') THEN p.status END, \
           CASE WHEN current.id IS NULL OR coalesce(current.ended_on, current.ends_on, $3) < $3 \
               THEN 'no_authorization' \
             WHEN current.storage_key IS NULL THEN 'authorization_without_file' \
             WHEN current.id <> o.partners_authorization_id OR current.storage_key <> o.partners_file_key \
               THEN 'partners_not_confirmed' END, \
           CASE WHEN p.purpose NOT IN ('sale', 'sale_and_rent') OR l.sale_price_cents IS NULL THEN 'no_price' END, \
           CASE WHEN NOT EXISTS (SELECT 1 FROM properties.catalogue_offer_photos op \
               JOIN properties.photos ph ON ph.workspace_id = op.workspace_id \
                 AND ph.property_id = op.property_id AND ph.id = op.photo_id \
               WHERE op.offer_id = o.id AND ph.status = 'ready') THEN 'no_photo' END, \
           CASE WHEN NOT l.is_checked THEN 'not_checked' END, \
           CASE WHEN o.held_at IS NOT NULL THEN 'held' END \
         ], NULL) AS holds) gate \
         WHERE o.workspace_id = ANY ($2) AND p.deleted_at IS NULL AND p.anonymized_at IS NULL \
         AND p.leaving_since IS NULL AND p.transferred_at IS NULL",
        current_authorization("'sale'", "$3")
    )
}

/// The captor sees their own offer, whoever it is for.
const SHOWN: &str = "cardinality(gate.holds) = 0 AND (o.workspace_id = $1 OR o.audience = 'everyone' \
     OR EXISTS (SELECT 1 FROM properties.catalogue_audiences r WHERE r.workspace_id = o.workspace_id \
       AND r.offer_id = o.id AND r.reader_workspace_id = $1))";

pub(super) fn shown() -> String {
    format!("{} AND {SHOWN}", joined())
}

/// Also an own one while it is out, for its page and its photos.
pub(super) fn shown_or_own() -> String {
    format!("{} AND (o.workspace_id = $1 OR ({SHOWN}))", joined())
}

/// Whether the authorization confirmed for the offer `o` of the property `p` was the one that counted for sale on every
/// day from `day` to `today`. That is the last to start, and with the days it only goes forward: the same one on both
/// ends was there on all of them. One that ended, expired or is without its file still counts: the gate closes it, and
/// it may come back.
pub(super) fn had_authorization_since(day: &str, today: &str) -> String {
    format!(
        "(EXISTS (SELECT 1 FROM ({}) before WHERE before.id = o.partners_authorization_id) \
         AND EXISTS (SELECT 1 FROM ({}) latest WHERE latest.id = o.partners_authorization_id \
           AND coalesce(latest.storage_key, o.partners_file_key) = o.partners_file_key))",
        current_authorization("'sale'", day),
        current_authorization("'sale'", today)
    )
}
