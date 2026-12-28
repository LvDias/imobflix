use std::collections::HashMap;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::photo_row::{self, PhotoRow};
use super::property_row::stored;
use super::site_listing_copy::{PUBLIC, is_offered, name_offer_photos, public};
use super::site_listing_gate::{Gate, HAS_HOLD, SHOWN};
use super::write_door::{WriteDoor, lock_property};
use crate::application::repositories::traits::{
    DraftPhoto, FoundListings, KeyedPhoto, ListingAddress, ListingCard, ListingCounts,
    ListingDraft, ListingFacets, ListingFilter, ListingRow, ListingRowFilter, ListingSort,
    MAX_HIGHLIGHTS, MAX_LISTINGS, PlaceCount, PropertyTax, PurposeState, RentTerms, SaleTerms,
    ShownCounts, ShownPhoto, SiteListing, SiteListingChange, SiteListingRepository, SitePhoto,
};
use crate::application::scope::Writer;
use crate::enterprise::entities::{Photo, automatic_title};
use crate::enterprise::value_objects::{
    Category, Guarantee, PhotoVersion, PriceKind, PropertyHold, PurposeHold, Status, TaxPeriod,
};

const FULL: &str = "O site aceita até 200 imóveis.";
const CLOSED: &str =
    "Este imóvel foi removido ou ficou sem os dados do proprietário e não vai ao site.";

pub struct PostgresSiteListingRepository {
    pool: PgPool,
    door: WriteDoor,
}

impl PostgresSiteListingRepository {
    pub fn new(door: impl Into<WriteDoor>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
        }
    }

    /// Everything of an answer is of the same moment.
    async fn reading(&self) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }
}

fn today() -> Date {
    clock::business_date(clock::now())
}

/// Of one account, `$1`, on the day `$2`.
fn shown() -> String {
    let gate = Gate {
        with_the_rest: false,
        today: "$2",
    };
    format!(
        "FROM {} WHERE p.workspace_id = $1 AND {SHOWN}",
        gate.joined()
    )
}

fn chosen_or_not() -> String {
    let gate = Gate {
        with_the_rest: true,
        today: "$2",
    };
    format!(
        "FROM {} WHERE p.workspace_id = $1 AND thing.is_here",
        gate.joined()
    )
}

/// Only what the public may see: a purpose that is not open has nothing here.
#[derive(sqlx::FromRow)]
struct ShownRow {
    property_id: Uuid,
    code_number: i32,
    title: Option<String>,
    description: Option<String>,
    category: String,
    is_reserved: bool,
    for_sale: bool,
    for_rent: bool,
    sale_price_cents: Option<i64>,
    accepts_financing: Option<bool>,
    accepts_exchange: Option<bool>,
    rent_cents: Option<i64>,
    guarantees: Vec<String>,
    available_from: Option<Date>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<String>,
    private_area: Option<Decimal>,
    total_area: Option<Decimal>,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    rooms: Option<i16>,
    floors: Option<i16>,
    built_in: Option<i16>,
    furnished: Option<bool>,
    private_bathroom: Option<bool>,
    state: String,
    city: String,
    district: String,
    published_at: OffsetDateTime,
    changed_at: OffsetDateTime,
}

fn shown_columns() -> String {
    format!(
        "l.property_id, l.title, l.description, p.status = 'reserved' AS is_reserved, gate.for_sale, \
         gate.for_rent, l.published_at, l.changed_at, {}",
        public("l")
    )
}

fn category(value: &str) -> Result<Category, UseCaseError> {
    stored("site_listings.category", Category::parse(value))
}

impl ShownRow {
    fn into_listing(self, photos: Vec<SitePhoto>) -> Result<SiteListing, UseCaseError> {
        let category = category(&self.category)?;
        let sale = self.sale_price_cents.filter(|_| self.for_sale);
        let rent = self.rent_cents.filter(|_| self.for_rent);
        let guarantees = self.guarantees.iter();
        let guarantees = guarantees
            .map(|one| stored("site_listings.guarantees", Guarantee::parse(one)))
            .collect::<Result<Vec<_>, _>>()?;
        let period = self.property_tax_period.as_deref();
        let period = period
            .map(|period| {
                stored(
                    "site_listings.property_tax_period",
                    TaxPeriod::parse(period),
                )
            })
            .transpose()?;
        let automatic = || automatic_title(category, self.bedrooms, &self.district, &self.city);
        let title = self.title.clone().unwrap_or_else(automatic);
        Ok(SiteListing {
            card: ListingCard {
                property_id: self.property_id,
                code_number: self.code_number,
                title,
                category,
                state: self.state,
                city: self.city,
                district: self.district,
                is_reserved: self.is_reserved,
                sale: sale.map(|price_cents| SaleTerms {
                    price_cents,
                    accepts_financing: self.accepts_financing == Some(true),
                    accepts_exchange: self.accepts_exchange == Some(true),
                }),
                rent: rent.map(|rent_cents| RentTerms {
                    rent_cents,
                    guarantees,
                    available_from: self.available_from,
                }),
                private_area: self.private_area,
                total_area: self.total_area,
                bedrooms: self.bedrooms,
                suites: self.suites,
                bathrooms: self.bathrooms,
                parking_spaces: self.parking_spaces,
                cover: stored("site_listing_photos.cover", photos.first().cloned())?,
            },
            description: self.description,
            condominium_fee_cents: self.condominium_fee_cents,
            property_tax: self
                .property_tax_cents
                .zip(period)
                .map(|(amount_cents, period)| PropertyTax {
                    amount_cents,
                    period,
                }),
            rooms: self.rooms,
            floors: self.floors,
            built_in: self.built_in,
            furnished: self.furnished,
            private_bathroom: self.private_bathroom,
            photos,
            published_at: self.published_at,
            changed_at: self.changed_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct SitePhotoRow {
    property_id: Uuid,
    public_key: Uuid,
    caption: Option<String>,
    version_widths: Vec<i32>,
    version_heights: Vec<i32>,
}

impl From<SitePhotoRow> for SitePhoto {
    fn from(row: SitePhotoRow) -> Self {
        let sizes = row.version_widths.iter().zip(&row.version_heights);
        let sizes = sizes.map(|(width, height)| PhotoVersion {
            width: width.unsigned_abs(),
            height: height.unsigned_abs(),
        });
        Self {
            public_key: row.public_key,
            caption: row.caption,
            sizes: sizes.collect(),
        }
    }
}

/// In the order of each property.
async fn photos_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<SitePhoto>>, UseCaseError> {
    let rows: Vec<SitePhotoRow> = sqlx::query_as(
        "SELECT sp.property_id, sp.public_key, sp.caption, ph.version_widths, ph.version_heights \
         FROM properties.site_listing_photos sp JOIN properties.photos ph ON ph.id = sp.photo_id \
         WHERE sp.workspace_id = $1 AND sp.property_id = ANY ($2) AND ph.status = 'ready' \
         ORDER BY ph.position",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .fetch_all(conn)
    .await?;
    let mut photos: HashMap<Uuid, Vec<SitePhoto>> = HashMap::new();
    for row in rows {
        let of_property = photos.entry(row.property_id).or_default();
        of_property.push(row.into());
    }
    Ok(photos)
}

async fn listings(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rows: Vec<ShownRow>,
) -> Result<Vec<SiteListing>, UseCaseError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.property_id).collect();
    let mut photos = photos_of(conn, workspace_id, &ids).await?;
    rows.into_iter()
        .map(|row| {
            let photos = photos.remove(&row.property_id).unwrap_or_default();
            row.into_listing(photos)
        })
        .collect()
}

async fn cards(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rows: Vec<ShownRow>,
) -> Result<Vec<ListingCard>, UseCaseError> {
    let listings = listings(conn, workspace_id, rows).await?;
    Ok(listings.into_iter().map(|listing| listing.card).collect())
}

fn count(value: i64) -> u64 {
    u64::try_from(value).unwrap_or_default()
}

fn small_count(value: i64) -> u32 {
    u32::try_from(value).unwrap_or_default()
}

const NEWEST: &str = "l.published_at DESC, l.code_number DESC";

fn order(filter: &ListingFilter) -> String {
    let price = price(filter.purpose);
    match (filter.sort, filter.category) {
        (ListingSort::PriceAsc, _) => format!("{price} ASC, {NEWEST}"),
        (ListingSort::PriceDesc, _) => format!("{price} DESC, {NEWEST}"),
        (ListingSort::AreaDesc, Some(_)) => {
            format!("coalesce(l.private_area, l.total_area) DESC NULLS LAST, {NEWEST}")
        }
        (ListingSort::AreaDesc, None) | (ListingSort::Newest, _) => NEWEST.into(),
    }
}

fn price(purpose: PriceKind) -> &'static str {
    match purpose {
        PriceKind::Sale => "l.sale_price_cents",
        PriceKind::Rent => "l.rent_cents",
    }
}

fn open_for(purpose: PriceKind) -> &'static str {
    match purpose {
        PriceKind::Sale => "gate.for_sale",
        PriceKind::Rent => "gate.for_rent",
    }
}

async fn facets(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    purpose: PriceKind,
) -> Result<ListingFacets, UseCaseError> {
    let sql = format!(
        "SELECT kind, min(name), count(*) FROM (SELECT l.category, l.city, l.district {} AND {}) shown \
         CROSS JOIN LATERAL (VALUES ('category', category), ('city', city), ('district', district)) \
           AS facet (kind, name) \
         WHERE name <> '' GROUP BY kind, properties.search_key(name) ORDER BY kind, properties.search_key(name)",
        shown(),
        open_for(purpose)
    );
    let rows: Vec<(String, String, i64)> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(today())
        .fetch_all(conn)
        .await?;
    let mut facets = ListingFacets::default();
    for (kind, name, found) in rows {
        let count = count(found);
        match kind.as_str() {
            "category" => facets.categories.push((category(&name)?, count)),
            "city" => facets.cities.push(PlaceCount { name, count }),
            _ => facets.districts.push(PlaceCount { name, count }),
        }
    }
    Ok(facets)
}

#[derive(sqlx::FromRow)]
struct PanelRow {
    property_id: Uuid,
    code_number: i32,
    title: Option<String>,
    category: String,
    bedrooms: Option<i16>,
    city: String,
    district: String,
    status: String,
    is_chosen: bool,
    is_checked: bool,
    has_photo: bool,
    has_sale: bool,
    sale_price_cents: Option<i64>,
    sale_held_by: Option<String>,
    sale_last_day: Option<Date>,
    has_rent: bool,
    rent_cents: Option<i64>,
    rent_held_by: Option<String>,
    rent_last_day: Option<Date>,
    highlight_position: Option<i16>,
    has_changed_text: bool,
    new_photos: i64,
    version: i64,
}

const PANEL: &str = "p.id AS property_id, p.code_number, l.title, p.category, p.bedrooms, p.city, p.district, \
     p.status, thing.is_chosen, thing.is_checked, thing.has_photo, sale.is_there AS has_sale, \
     sale.price_cents AS sale_price_cents, sale.held_by AS sale_held_by, sale.last_day AS sale_last_day, \
     rent.is_there AS has_rent, rent.price_cents AS rent_cents, rent.held_by AS rent_held_by, \
     rent.last_day AS rent_last_day, l.highlight_position, \
     coalesce(l.source_text_hash <> sha256(convert_to(coalesce(p.description, ''), 'UTF8')), false) \
       AS has_changed_text, \
     (SELECT count(*) FROM properties.photos ph WHERE (thing.is_chosen OR EXISTS (SELECT 1 \
         FROM properties.catalogue_offers o WHERE o.workspace_id = p.workspace_id AND o.property_id = p.id)) \
       AND ph.workspace_id = p.workspace_id \
       AND ph.property_id = p.id AND ph.status = 'ready' AND ph.id <> ALL (l.seen_photo_ids) \
       AND NOT EXISTS (SELECT 1 FROM properties.site_listing_photos sp WHERE sp.photo_id = ph.id)) \
       AS new_photos, \
     coalesce(l.version, 0) AS version";

/// Of the texts of the property that a check is made from, and that nothing else would tell that changed.
const SOURCE_HASH: &str = "encode(sha256(convert_to(\
     jsonb_build_array(p.description, p.state, p.city, p.district)::text, 'UTF8')), 'hex')";

impl PanelRow {
    fn automatic_title(&self) -> Result<String, UseCaseError> {
        let category = category(&self.category)?;
        Ok(automatic_title(
            category,
            self.bedrooms,
            &self.district,
            &self.city,
        ))
    }

    fn purpose(
        &self,
        purpose: PriceKind,
        (price_cents, held_by, authorization_ends_on): (Option<i64>, &Option<String>, Option<Date>),
    ) -> Result<PurposeState, UseCaseError> {
        let held_by = held_by.as_deref();
        let held_by = held_by
            .map(|reason| stored("site_listings.hold", PurposeHold::parse(reason)))
            .transpose()?;
        let no_price = price_cents.is_none().then_some(PurposeHold::NoPrice);
        Ok(PurposeState {
            purpose,
            price_cents,
            holds: held_by.into_iter().chain(no_price).collect(),
            authorization_ends_on,
        })
    }

    fn into_row(self, cover: Option<Photo>) -> Result<ListingRow, UseCaseError> {
        let status = stored("properties.status", Status::parse(&self.status))?;
        let by_status = match status {
            Status::Sold => Some(PropertyHold::Sold),
            Status::Rented => Some(PropertyHold::Rented),
            Status::OffMarket => Some(PropertyHold::OffMarket),
            Status::Available | Status::Reserved => None,
        };
        let no_photo = (!self.has_photo).then_some(PropertyHold::NoPhoto);
        let not_checked = (!self.is_chosen || !self.is_checked).then_some(PropertyHold::NotChecked);
        let sale = (
            self.sale_price_cents,
            &self.sale_held_by,
            self.sale_last_day,
        );
        let rent = (self.rent_cents, &self.rent_held_by, self.rent_last_day);
        let mut purposes = Vec::new();
        if self.has_sale {
            purposes.push(self.purpose(PriceKind::Sale, sale)?);
        }
        if self.has_rent {
            purposes.push(self.purpose(PriceKind::Rent, rent)?);
        }
        let automatic = self.automatic_title()?;
        Ok(ListingRow {
            property_id: self.property_id,
            code_number: self.code_number,
            title: self.title.unwrap_or(automatic),
            cover,
            is_chosen: self.is_chosen,
            is_reserved: status == Status::Reserved,
            holds: by_status
                .into_iter()
                .chain(no_photo)
                .chain(not_checked)
                .collect(),
            purposes,
            highlight_position: self.highlight_position,
            has_changed_text: self.has_changed_text,
            new_photos: small_count(self.new_photos),
            version: self.version,
        })
    }
}

/// The first one of the site, or of the property while it is not there.
async fn covers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<HashMap<Uuid, Photo>, UseCaseError> {
    let sql = format!(
        "SELECT DISTINCT ON (ph.property_id) {} FROM properties.photos ph \
         LEFT JOIN properties.site_listings l ON l.workspace_id = ph.workspace_id \
           AND l.property_id = ph.property_id AND l.is_chosen \
         WHERE ph.workspace_id = $1 AND ph.property_id = ANY ($2) AND ph.status = 'ready' \
         AND (l.property_id IS NULL OR EXISTS (SELECT 1 FROM properties.site_listing_photos sp \
           WHERE sp.photo_id = ph.id)) \
         ORDER BY ph.property_id, ph.position",
        photo_row::COLUMNS
    );
    let rows: Vec<PhotoRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(property_ids)
        .fetch_all(conn)
        .await?;
    rows.into_iter()
        .map(|row| {
            let photo = Photo::try_from(row)?;
            Ok((photo.record().owner.id(), photo))
        })
        .collect()
}

async fn panel_row(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<Option<ListingRow>, UseCaseError> {
    let sql = format!("SELECT {PANEL} {} AND p.id = $3", chosen_or_not());
    let row: Option<PanelRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(today())
        .bind(property_id)
        .fetch_optional(&mut *conn)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let cover = covers(conn, workspace_id, &[property_id]).await?;
    row.into_row(cover.into_values().next()).map(Some)
}

/// One at a time in the account: the limit, and the place of each highlight, are of all of them.
pub(super) async fn lock_listings(
    conn: &mut PgConnection,
    workspace_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('properties.site_listings:' || $1, 0))",
    )
    .bind(workspace_id.to_string())
    .execute(conn)
    .await?;
    Ok(())
}

/// The version and whether it is on the site. The property is already locked.
pub(super) async fn held(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
    read_version: i64,
) -> Result<bool, UseCaseError> {
    let row: Option<(i64, bool)> = sqlx::query_as(
        "SELECT version, is_chosen FROM properties.site_listings \
         WHERE workspace_id = $1 AND property_id = $2 FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(property_id)
    .fetch_optional(conn)
    .await?;
    let (version, is_chosen) = row.unwrap_or_default();
    match version == read_version {
        true => Ok(is_chosen),
        false => Err(UseCaseError::Conflict("site_listing".into())),
    }
}

/// With the property locked. A place or a text that changed after it was read was not checked by who saves.
async fn same_source(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    change: &SiteListingChange,
) -> Result<(), UseCaseError> {
    let sql = format!(
        "SELECT {SOURCE_HASH} = $3 FROM properties.properties p \
         WHERE p.workspace_id = $1 AND p.id = $2"
    );
    let is_same: bool = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(change.property_id)
        .bind(&change.source_hash)
        .fetch_one(conn)
        .await?;
    match is_same {
        true => Ok(()),
        false => Err(UseCaseError::Conflict("site_listing".into())),
    }
}

/// The texts and the photos of the copy, and whether it is on the site. The property is already locked. The photos that
/// stay keep their addresses while the copy was on the site or is offered in the catalogue.
///
/// The first offer of a property goes in this order: the copy, by this function with `is_offered` false; the row of the
/// offer, which needs the copy; and then `name_offer_photos`, which needs both. Every write of the offer raises the
/// version of the copy too, which is the only one that the screen sends back.
pub(super) async fn write_copy(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    change: &SiteListingChange,
    is_on_site: bool,
    is_offered: bool,
) -> Result<(), UseCaseError> {
    lock_listings(conn, workspace_id).await?;
    let was_chosen = held(conn, workspace_id, change.property_id, change.version).await?;
    if is_on_site && !was_chosen {
        let chosen: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.site_listings WHERE workspace_id = $1 AND is_chosen",
        )
        .bind(workspace_id)
        .fetch_one(&mut *conn)
        .await?;
        if chosen >= MAX_LISTINGS {
            return Err(UseCaseError::Refused(FULL.into()));
        }
    }
    same_source(conn, workspace_id, change).await?;
    let sql = format!(
        "INSERT INTO properties.site_listings AS l (property_id, workspace_id, title, description, \
         is_chosen, is_checked, checked_at, checked_by_member_id, seen_photo_ids, source_text_hash, published_at, \
         changed_at, version, {}) \
         SELECT p.id, p.workspace_id, $3, $4, $7, true, now(), $5, \
         ARRAY (SELECT ph.id FROM properties.photos ph WHERE ph.workspace_id = $1 AND ph.property_id = $2 \
           AND ph.status = 'ready' AND ph.id = ANY ($8)), \
         sha256(convert_to(coalesce(p.description, ''), 'UTF8')), now(), now(), 1, {} \
         FROM properties.properties p WHERE p.workspace_id = $1 AND p.id = $2 \
         ON CONFLICT (property_id) DO UPDATE SET title = excluded.title, \
         description = excluded.description, is_chosen = excluded.is_chosen, \
         is_checked = CASE WHEN $6 THEN l.is_checked ELSE true END, \
         highlight_position = CASE WHEN excluded.is_chosen THEN l.highlight_position END, \
         checked_at = CASE WHEN $6 THEN l.checked_at ELSE excluded.checked_at END, \
         checked_by_member_id = CASE WHEN $6 THEN l.checked_by_member_id ELSE excluded.checked_by_member_id END, \
         seen_photo_ids = CASE WHEN $6 THEN l.seen_photo_ids ELSE excluded.seen_photo_ids END, \
         source_text_hash = CASE WHEN $6 THEN l.source_text_hash ELSE excluded.source_text_hash END, \
         published_at = CASE WHEN l.is_chosen THEN l.published_at ELSE excluded.published_at END, \
         changed_at = CASE WHEN l.is_chosen AND l.title IS NOT DISTINCT FROM excluded.title \
           AND l.description IS NOT DISTINCT FROM excluded.description \
           THEN l.changed_at ELSE excluded.changed_at END, \
         version = l.version + 1",
        PUBLIC.join(", "),
        public("p")
    );
    sqlx::query(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(change.property_id)
        .bind(&change.title)
        .bind(&change.description)
        .bind(change.member_id)
        .bind(change.keeps_new_photos)
        .bind(is_on_site)
        .bind(&change.seen_photo_ids)
        .execute(&mut *conn)
        .await?;
    if write_photos(conn, workspace_id, change, was_chosen || is_offered).await? {
        super::site_listing_copy::touch(conn, workspace_id, change.property_id).await?;
    }
    if is_offered {
        name_offer_photos(conn, workspace_id, change.property_id).await?;
    }
    Ok(())
}

async fn write_photos(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    change: &SiteListingChange,
    keeps_photos: bool,
) -> Result<bool, UseCaseError> {
    let ids: Vec<Uuid> = change.photos.iter().map(|photo| photo.photo_id).collect();
    let captions: Vec<Option<&str>> = change
        .photos
        .iter()
        .map(|photo| photo.caption.as_deref())
        .collect();
    let ready: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.photos WHERE workspace_id = $1 AND property_id = $2 \
         AND id = ANY ($3) AND status = 'ready'",
    )
    .bind(workspace_id)
    .bind(change.property_id)
    .bind(&ids)
    .fetch_one(&mut *conn)
    .await?;
    if usize::try_from(ready) != Ok(ids.len()) {
        return Err(UseCaseError::validation(
            "photos",
            "Uma das fotos não está mais no imóvel ou ainda não está pronta. Atualize a página.",
        ));
    }
    let removed = sqlx::query(
        "DELETE FROM properties.site_listing_photos WHERE workspace_id = $1 AND property_id = $2 \
         AND NOT ($4 AND photo_id = ANY ($3))",
    )
    .bind(workspace_id)
    .bind(change.property_id)
    .bind(&ids)
    .bind(keeps_photos)
    .execute(&mut *conn)
    .await?;
    let written = sqlx::query(
        "INSERT INTO properties.site_listing_photos AS sp (public_key, workspace_id, property_id, photo_id, caption) \
         SELECT gen_random_uuid(), $1, $2, chosen.* FROM unnest($3::uuid[], $4::text[]) AS chosen (photo_id, caption) \
         ON CONFLICT (photo_id) DO UPDATE SET caption = excluded.caption \
         WHERE sp.caption IS DISTINCT FROM excluded.caption",
    )
    .bind(workspace_id)
    .bind(change.property_id)
    .bind(&ids)
    .bind(&captions)
    .execute(conn)
    .await?;
    Ok(removed.rows_affected() + written.rows_affected() > 0)
}

#[async_trait]
impl SiteListingRepository for PostgresSiteListingRepository {
    async fn shown_counts(&self, workspace_id: Uuid) -> Result<ShownCounts, UseCaseError> {
        let sql = format!(
            "SELECT count(*), count(*) FILTER (WHERE gate.for_sale), \
             count(*) FILTER (WHERE gate.for_rent) {}",
            shown()
        );
        let (total, for_sale, for_rent) = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today())
            .fetch_one(&self.pool)
            .await?;
        Ok(ShownCounts {
            total: count(total),
            for_sale: count(for_sale),
            for_rent: count(for_rent),
        })
    }

    async fn page(
        &self,
        workspace_id: Uuid,
        filter: &ListingFilter,
        page: PageRequest,
    ) -> Result<FoundListings, UseCaseError> {
        let mut tx = self.reading().await?;
        let price = price(filter.purpose);
        let filtered = format!(
            "{} AND {} AND ($3::text IS NULL OR l.category = $3) \
             AND ($4::text IS NULL OR properties.search_key(l.city) = properties.search_key($4)) \
             AND ($5::text IS NULL OR properties.search_key(l.district) = properties.search_key($5)) \
             AND ($6::bigint IS NULL OR {price} >= $6) AND ($7::bigint IS NULL OR {price} <= $7) \
             AND ($8::smallint IS NULL OR l.bedrooms >= $8) \
             AND ($9::smallint IS NULL OR l.parking_spaces >= $9)",
            shown(),
            open_for(filter.purpose)
        );
        macro_rules! bound {
            ($query:expr) => {
                $query
                    .bind(workspace_id)
                    .bind(today())
                    .bind(filter.category.map(Category::as_str))
                    .bind(&filter.city)
                    .bind(&filter.district)
                    .bind(filter.min_price_cents)
                    .bind(filter.max_price_cents)
                    .bind(filter.min_bedrooms)
                    .bind(filter.min_parking_spaces)
            };
        }
        let total = format!("SELECT count(*) {filtered}");
        let total: i64 = bound!(sqlx::query_scalar(AssertSqlSafe(total)))
            .fetch_one(&mut *tx)
            .await?;
        let sql = format!(
            "SELECT {} {filtered} ORDER BY {} LIMIT $10 OFFSET $11",
            shown_columns(),
            order(filter)
        );
        let rows: Vec<ShownRow> = bound!(sqlx::query_as(AssertSqlSafe(sql)))
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *tx)
            .await?;
        Ok(FoundListings {
            items: cards(&mut tx, workspace_id, rows).await?,
            total: count(total),
            facets: facets(&mut tx, workspace_id, filter.purpose).await?,
        })
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        code_number: i32,
    ) -> Result<Option<SiteListing>, UseCaseError> {
        let mut tx = self.reading().await?;
        let sql = format!(
            "SELECT {} {} AND l.code_number = $3",
            shown_columns(),
            shown()
        );
        let row: Option<ShownRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today())
            .bind(code_number)
            .fetch_optional(&mut *tx)
            .await?;
        let found = listings(&mut tx, workspace_id, row.into_iter().collect()).await?;
        Ok(found.into_iter().next())
    }

    async fn similar(
        &self,
        workspace_id: Uuid,
        code_number: i32,
        limit: u32,
    ) -> Result<Vec<ListingCard>, UseCaseError> {
        let mut tx = self.reading().await?;
        let sql = format!(
            "WITH shown AS MATERIALIZED (SELECT {} {}) \
             SELECT other.* FROM shown other JOIN shown this ON this.code_number = $3 \
             WHERE other.code_number <> $3 \
             AND ((other.for_sale AND this.for_sale) OR (other.for_rent AND this.for_rent)) \
             AND properties.search_key(other.state) = properties.search_key(this.state) \
             AND properties.search_key(other.city) = properties.search_key(this.city) \
             AND properties.search_key(other.district) = properties.search_key(this.district) \
             ORDER BY other.published_at DESC, other.code_number DESC LIMIT $4",
            shown_columns(),
            shown()
        );
        let rows: Vec<ShownRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today())
            .bind(code_number)
            .bind(i64::from(limit))
            .fetch_all(&mut *tx)
            .await?;
        cards(&mut tx, workspace_id, rows).await
    }

    async fn highlights(
        &self,
        workspace_id: Uuid,
    ) -> Result<(bool, Vec<ListingCard>), UseCaseError> {
        let mut tx = self.reading().await?;
        for (are_chosen, only, order) in [
            (
                true,
                "l.highlight_position IS NOT NULL",
                "l.highlight_position",
            ),
            (false, "true", NEWEST),
        ] {
            let sql = format!(
                "SELECT {} {} AND {only} ORDER BY {order} LIMIT {MAX_HIGHLIGHTS}",
                shown_columns(),
                shown()
            );
            let rows: Vec<ShownRow> = sqlx::query_as(AssertSqlSafe(sql))
                .bind(workspace_id)
                .bind(today())
                .fetch_all(&mut *tx)
                .await?;
            if !rows.is_empty() {
                return Ok((are_chosen, cards(&mut tx, workspace_id, rows).await?));
            }
        }
        Ok((false, Vec::new()))
    }

    async fn addresses(&self, workspace_id: Uuid) -> Result<Vec<ListingAddress>, UseCaseError> {
        let sql = format!(
            "SELECT l.code_number, l.title, l.category, l.bedrooms, l.district, l.city, l.changed_at {} \
             ORDER BY l.code_number",
            shown()
        );
        #[derive(sqlx::FromRow)]
        struct Row {
            code_number: i32,
            title: Option<String>,
            category: String,
            bedrooms: Option<i16>,
            district: String,
            city: String,
            changed_at: OffsetDateTime,
        }
        let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today())
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter()
            .map(|row| {
                let category = category(&row.category)?;
                let automatic =
                    || automatic_title(category, row.bedrooms, &row.district, &row.city);
                Ok(ListingAddress {
                    code_number: row.code_number,
                    title: row.title.clone().unwrap_or_else(automatic),
                    changed_at: row.changed_at,
                })
            })
            .collect()
    }

    async fn keyed_photos(
        &self,
        workspace_id: Uuid,
        public_keys: &[Uuid],
    ) -> Result<Vec<KeyedPhoto>, UseCaseError> {
        #[derive(sqlx::FromRow)]
        struct Row {
            #[sqlx(flatten)]
            photo: SitePhotoRow,
            code_number: i32,
            title: Option<String>,
            category: String,
            bedrooms: Option<i16>,
            district: String,
            city: String,
            is_shown: bool,
        }
        let gate = Gate {
            with_the_rest: false,
            today: "$2",
        };
        let sql = format!(
            "SELECT chosen.property_id, chosen.public_key, chosen.caption, ph.version_widths, ph.version_heights, \
             l.code_number, l.title, l.category, l.bedrooms, l.district, l.city, \
             {SHOWN} AND ph.status = 'ready' AS is_shown FROM {} \
             JOIN properties.site_listing_photos chosen \
               ON chosen.workspace_id = p.workspace_id AND chosen.property_id = p.id \
             JOIN properties.photos ph ON ph.id = chosen.photo_id \
             WHERE p.workspace_id = $1 AND chosen.public_key = ANY ($3) AND thing.is_here",
            gate.joined()
        );
        let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today())
            .bind(public_keys)
            .fetch_all(&self.pool)
            .await?;
        let photos = rows.into_iter().map(|row| {
            let category = category(&row.category)?;
            let automatic = || automatic_title(category, row.bedrooms, &row.district, &row.city);
            let title = row.title.clone().unwrap_or_else(automatic);
            Ok(KeyedPhoto {
                public_key: row.photo.public_key,
                code_number: row.code_number,
                shown: row.is_shown.then(|| ShownPhoto {
                    title,
                    photo: row.photo.into(),
                }),
            })
        });
        photos.collect()
    }

    async fn account_of_photo(&self, public_key: Uuid) -> Result<Option<Uuid>, UseCaseError> {
        let account = sqlx::query_scalar(
            "SELECT workspace_id FROM properties.site_listing_photos WHERE public_key = $1",
        );
        Ok(account.bind(public_key).fetch_optional(&self.pool).await?)
    }

    async fn shown_photo(&self, public_key: Uuid) -> Result<Option<Photo>, UseCaseError> {
        let gate = Gate {
            with_the_rest: false,
            today: "$2",
        };
        let sql = format!(
            "SELECT {} FROM properties.site_listing_photos chosen \
             JOIN properties.photos ph ON ph.id = chosen.photo_id AND ph.status = 'ready' \
             WHERE chosen.public_key = $1 AND EXISTS (SELECT 1 FROM {} \
               WHERE p.workspace_id = chosen.workspace_id AND p.id = chosen.property_id AND {SHOWN})",
            photo_row::COLUMNS,
            gate.joined()
        );
        let row: Option<PhotoRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(public_key)
            .bind(today())
            .fetch_optional(&self.pool)
            .await?;
        row.map(Photo::try_from).transpose()
    }

    async fn counts(&self, workspace_id: Uuid) -> Result<ListingCounts, UseCaseError> {
        let sql = format!(
            "SELECT count(*), count(*) FILTER (WHERE gate.is_ready), \
             count(*) FILTER (WHERE gate.for_sale), count(*) FILTER (WHERE gate.for_rent), \
             count(*) FILTER (WHERE {HAS_HOLD}), \
             count(*) FILTER (WHERE NOT thing.is_checked) {} AND thing.is_chosen",
            chosen_or_not()
        );
        let (chosen, shown, for_sale, for_rent, with_hold, waiting_check) =
            sqlx::query_as(AssertSqlSafe(sql))
                .bind(workspace_id)
                .bind(today())
                .fetch_one(&self.pool)
                .await?;
        Ok(ListingCounts {
            chosen: small_count(chosen),
            shown: small_count(shown),
            shown_for_sale: small_count(for_sale),
            shown_for_rent: small_count(for_rent),
            with_hold: small_count(with_hold),
            waiting_check: small_count(waiting_check),
        })
    }

    async fn rows(
        &self,
        workspace_id: Uuid,
        filter: &ListingRowFilter,
        code_number: Option<i32>,
        page: PageRequest,
    ) -> Result<(Vec<ListingRow>, u64), UseCaseError> {
        let mut tx = self.reading().await?;
        let filtered = format!(
            "{} AND thing.is_chosen = $3 AND (NOT $4 OR gate.is_ready) AND (NOT $5 OR ({HAS_HOLD})) \
             AND ($6::text IS NULL OR p.code_number = $7 \
               OR strpos(properties.search_key(coalesce(l.title, '') || ' ' || p.title), \
                 (SELECT properties.search_key($6))) > 0)",
            chosen_or_not()
        );
        macro_rules! bound {
            ($query:expr) => {
                $query
                    .bind(workspace_id)
                    .bind(today())
                    .bind(filter.is_chosen)
                    .bind(filter.only_ready)
                    .bind(filter.has_hold)
                    .bind(&filter.search)
                    .bind(code_number)
            };
        }
        let total = format!("SELECT count(*) {filtered}");
        let total: i64 = bound!(sqlx::query_scalar(AssertSqlSafe(total)))
            .fetch_one(&mut *tx)
            .await?;
        let sql = format!(
            "SELECT {PANEL} {filtered} \
             ORDER BY thing.is_checked, gate.is_ready DESC, l.published_at DESC NULLS LAST, p.code_number DESC \
             LIMIT $8 OFFSET $9"
        );
        let rows: Vec<PanelRow> = bound!(sqlx::query_as(AssertSqlSafe(sql)))
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *tx)
            .await?;
        let ids: Vec<Uuid> = rows.iter().map(|row| row.property_id).collect();
        let mut covers = covers(&mut tx, workspace_id, &ids).await?;
        let rows = rows.into_iter().map(|row| {
            let cover = covers.remove(&row.property_id);
            row.into_row(cover)
        });
        Ok((rows.collect::<Result<_, _>>()?, count(total)))
    }

    async fn row(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<ListingRow>, UseCaseError> {
        let mut tx = self.reading().await?;
        panel_row(&mut tx, workspace_id, property_id).await
    }

    async fn draft(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<Option<ListingDraft>, UseCaseError> {
        #[derive(sqlx::FromRow)]
        struct Texts {
            title: Option<String>,
            description: Option<String>,
            property_description: Option<String>,
            category: String,
            bedrooms: Option<i16>,
            district: String,
            city: String,
            source_hash: String,
        }
        #[derive(sqlx::FromRow)]
        struct Row {
            #[sqlx(flatten)]
            photo: PhotoRow,
            is_chosen: bool,
            site_caption: Option<String>,
        }
        let mut tx = self.reading().await?;
        let Some(row) = panel_row(&mut tx, workspace_id, property_id).await? else {
            return Ok(None);
        };
        let sql = format!(
            "SELECT l.title, CASE WHEN l.property_id IS NULL THEN p.description ELSE l.description END \
               AS description, p.description AS property_description, p.category, p.bedrooms, p.district, p.city, \
               {SOURCE_HASH} AS source_hash \
             FROM properties.properties p LEFT JOIN properties.site_listings l \
               ON l.workspace_id = p.workspace_id AND l.property_id = p.id \
             WHERE p.workspace_id = $1 AND p.id = $2"
        );
        let texts: Texts = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .fetch_one(&mut *tx)
            .await?;
        let sql = format!(
            "SELECT {}, sp.photo_id IS NOT NULL AS is_chosen, \
             CASE WHEN sp.photo_id IS NULL THEN ph.caption ELSE sp.caption END AS site_caption \
             FROM properties.photos ph LEFT JOIN properties.site_listing_photos sp ON sp.photo_id = ph.id \
             WHERE ph.workspace_id = $1 AND ph.property_id = $2 ORDER BY ph.position",
            photo_row::COLUMNS
        );
        let photos: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .fetch_all(&mut *tx)
            .await?;
        let photos = photos.into_iter().map(|row| {
            Ok(DraftPhoto {
                photo: Photo::try_from(row.photo)?,
                is_chosen: row.is_chosen,
                caption: row.site_caption,
            })
        });
        let category = category(&texts.category)?;
        Ok(Some(ListingDraft {
            row,
            title: texts.title,
            automatic_title: automatic_title(
                category,
                texts.bedrooms,
                &texts.district,
                &texts.city,
            ),
            description: texts.description,
            property_description: texts.property_description,
            photos: photos.collect::<Result<_, UseCaseError>>()?,
            source_hash: texts.source_hash,
        }))
    }

    async fn save(
        &self,
        writer: &Writer<'_>,
        change: SiteListingChange,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        if lock_property(&mut tx, writer, change.property_id)
            .await?
            .is_closed
        {
            return Err(UseCaseError::Refused(CLOSED.into()));
        }
        let is_offered = is_offered(&mut tx, workspace_id, change.property_id).await?;
        write_copy(&mut tx, workspace_id, &change, true, is_offered).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn take_off(
        &self,
        writer: &Writer<'_>,
        property_id: Uuid,
        version: i64,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        lock_property(&mut tx, writer, property_id).await?;
        if held(&mut tx, workspace_id, property_id, version).await? {
            sqlx::query(
                "UPDATE properties.site_listings SET is_chosen = false, highlight_position = NULL, \
                 version = version + 1 WHERE workspace_id = $1 AND property_id = $2",
            )
            .bind(workspace_id)
            .bind(property_id)
            .execute(&mut *tx)
            .await?;
            outbox::publish(&mut tx, &audit).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn highlight(
        &self,
        writer: &Writer<'_>,
        property_ids: &[Uuid],
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        lock_listings(&mut tx, workspace_id).await?;
        let chosen: Vec<Uuid> = sqlx::query_scalar(
            "SELECT property_id FROM properties.site_listings \
             WHERE workspace_id = $1 AND is_chosen \
             AND (highlight_position IS NOT NULL OR property_id = ANY ($2)) \
             ORDER BY property_id FOR UPDATE",
        )
        .bind(workspace_id)
        .bind(property_ids)
        .fetch_all(&mut *tx)
        .await?;
        if !property_ids.iter().all(|id| chosen.contains(id)) {
            return Err(UseCaseError::validation(
                "property_ids",
                "Um destes imóveis não está mais no site. Atualize a página.",
            ));
        }
        sqlx::query(
            "UPDATE properties.site_listings l SET highlight_position = \
             array_position($2::uuid[], l.property_id)::smallint \
             WHERE l.workspace_id = $1 AND l.property_id = ANY ($3)",
        )
        .bind(workspace_id)
        .bind(property_ids)
        .bind(&chosen)
        .execute(&mut *tx)
        .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn record(&self, audit: OutboxEvent) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
