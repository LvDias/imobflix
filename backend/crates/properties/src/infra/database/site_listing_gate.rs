use super::postgres_property_repository::current_authorization;

/// The rule of the site, in the only place it is written. It joins `p`, the property, `l`, its listing, `thing`, what
/// holds the whole of it, `sale` and `rent`, each purpose by itself, and `gate`, what the public sees now.
/// `today` is the day of the account, so the last day of an authorization still counts.
pub struct Gate {
    /// Also the properties without a listing.
    pub with_the_rest: bool,
    pub today: &'static str,
}

impl Gate {
    pub fn joined(&self) -> String {
        let join = if self.with_the_rest { "LEFT" } else { "INNER" };
        format!(
            "properties.properties p {join} JOIN properties.site_listings l \
               ON l.workspace_id = p.workspace_id AND l.property_id = p.id \
             CROSS JOIN LATERAL (SELECT \
               p.deleted_at IS NULL AND p.anonymized_at IS NULL AND p.leaving_since IS NULL \
                 AND p.transferred_at IS NULL AS is_here, \
               coalesce(l.is_chosen, false) AS is_chosen, \
               l.is_chosen IS NOT TRUE OR l.is_checked AS is_checked, \
               p.status IN ('available', 'reserved') AS is_on_offer, \
               EXISTS (SELECT 1 FROM properties.photos ph WHERE ph.workspace_id = p.workspace_id \
                 AND ph.property_id = p.id AND ph.status = 'ready' \
                 AND (l.is_chosen IS NOT TRUE OR EXISTS (SELECT 1 FROM properties.site_listing_photos sp \
                   WHERE sp.photo_id = ph.id))) AS has_photo) thing \
             CROSS JOIN LATERAL ({}) sale CROSS JOIN LATERAL ({}) rent \
             CROSS JOIN LATERAL (SELECT is_free, is_free AND sale.is_open AS for_sale, \
               is_free AND rent.is_open AS for_rent, is_free AND (sale.is_open OR rent.is_open) AS is_ready \
               FROM (SELECT thing.is_here AND thing.is_on_offer AND thing.has_photo \
                 AND thing.is_checked AS is_free) whole) gate",
            self.purpose("sale", "p.sale_price_cents"),
            self.purpose("rent", "p.rent_cents"),
        )
    }

    fn purpose(&self, kind: &str, price: &str) -> String {
        let today = self.today;
        let given = "SELECT 1 FROM properties.authorizations a \
             WHERE a.workspace_id = p.workspace_id AND a.property_id = p.id";
        let current = current_authorization(&format!("'{kind}'"), today);
        format!(
            "SELECT p.purpose IN ('{kind}', 'sale_and_rent') AS is_there, {price} AS price_cents, \
             held.reason AS held_by, held.last_day, \
             p.purpose IN ('{kind}', 'sale_and_rent') AND {price} IS NOT NULL AND held.reason IS NULL AS is_open \
             FROM (SELECT coalesce(current.ended_on, current.ends_on) AS last_day, CASE \
               WHEN coalesce(current.ended_on, current.ends_on, {today}) < {today} THEN 'authorization_over' \
               WHEN current.id IS NOT NULL AND current.storage_key IS NULL THEN 'authorization_without_file' \
               WHEN current.id IS NOT NULL THEN NULL \
               WHEN EXISTS ({given} AND a.purpose IN ('{kind}', 'sale_and_rent')) THEN 'authorization_not_started' \
               WHEN EXISTS ({given} AND a.starts_on <= {today} \
                 AND coalesce(a.ended_on, a.ends_on, {today}) >= {today}) THEN 'authorization_for_other_purpose' \
               ELSE 'no_authorization' END AS reason \
               FROM (SELECT 1) one LEFT JOIN LATERAL ({current}) current ON true) held"
        )
    }
}

pub const SHOWN: &str = "thing.is_chosen AND gate.is_ready";

/// Something chosen that is out, in one purpose or in all of them.
pub const HAS_HOLD: &str = "thing.is_chosen AND (NOT gate.is_free OR (sale.is_there AND NOT sale.is_open) \
     OR (rent.is_there AND NOT rent.is_open))";
