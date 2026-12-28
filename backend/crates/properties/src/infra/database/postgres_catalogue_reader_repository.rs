use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{UseCaseError, clock};
use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::catalogue_gate::{had_authorization_since, shown, shown_or_own};
use super::photo_row::{self, PhotoRow};
use super::property_row::stored;
use crate::application::repositories::traits::PropertyTax;
use crate::application::repositories::traits::catalogue_reader_repository::{
    MAX_OFFERS_LISTED, MAX_PHOTO_WIDTH, OFFERS_PER_PAGE, OfferedAddress, OfferedCaptor,
    OfferedCard, OfferedCity, OfferedFilter, OfferedHold, OfferedPage, OfferedPhoto, OfferedPlaces,
    OfferedProperty, OfferedPropertyRepository, OfferedSort,
};
use crate::application::scope::CatalogueViewer;
use crate::application::usecases::catalogue_reader::OfferedProperties;
use crate::context::PropertiesContext;
use crate::enterprise::entities::{Photo, automatic_title};
use crate::enterprise::value_objects::{Category, PhotoVersion, TaxPeriod};

/// The properties that others offer, for who looks. Who asks also checks that the catalogue is on.
pub fn offered_properties(context: &PropertiesContext) -> OfferedProperties {
    let offers = PostgresOfferedPropertyRepository {
        pool: context.pool.clone(),
        now: clock::now,
    };
    OfferedProperties::new(Arc::new(offers), context.storage.clone())
}

struct PostgresOfferedPropertyRepository {
    pool: PgPool,
    /// Another one only in a test of midnight.
    now: fn() -> OffsetDateTime,
}

/// Criterion 7, one by one and never by the list of the site.
const CARD: &str = "o.id AS offer_id, o.workspace_id AS captor_workspace_id, l.code_number, l.title, l.category, \
     l.state, l.city, l.district, p.status = 'reserved' AS is_reserved, l.sale_price_cents, l.private_area, \
     l.total_area, l.bedrooms, l.suites, l.bathrooms, l.parking_spaces";
const DETAILS: &str = "l.description, l.accepts_financing, l.accepts_exchange, l.condominium_fee_cents, \
     l.property_tax_cents, l.property_tax_period, l.rooms, l.floors, l.built_in, l.furnished, l.private_bathroom, \
     o.offered_at, gate.holds";
/// Criterion 25.
const ADDRESS: &str = "p.street, p.street_number, p.complement, p.block, p.unit, p.floor, p.condominium_name, \
     p.zip_code, p.district, p.city, p.state";
const PLACES: &str = "l.state, l.city, l.district, l.category";
const CAPTOR: &str = "o.workspace_id, l.code_number, p.status = 'reserved'";
const PHOTO: &str =
    "op.offer_id, op.catalogue_key, sp.caption, ph.version_widths, ph.version_heights";
/// By the index `site_listings_place_idx`.
const PLACE: &str = "l.state = $4 AND properties.search_key(l.city) = properties.search_key($5)";

#[derive(sqlx::FromRow)]
struct CardRow {
    offer_id: Uuid,
    captor_workspace_id: Uuid,
    code_number: i32,
    title: Option<String>,
    category: String,
    state: String,
    city: String,
    district: String,
    is_reserved: bool,
    sale_price_cents: Option<i64>,
    private_area: Option<Decimal>,
    total_area: Option<Decimal>,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
}

#[derive(sqlx::FromRow)]
struct OfferRow {
    #[sqlx(flatten)]
    card: CardRow,
    description: Option<String>,
    accepts_financing: Option<bool>,
    accepts_exchange: Option<bool>,
    condominium_fee_cents: Option<i64>,
    property_tax_cents: Option<i64>,
    property_tax_period: Option<String>,
    rooms: Option<i16>,
    floors: Option<i16>,
    built_in: Option<i16>,
    furnished: Option<bool>,
    private_bathroom: Option<bool>,
    offered_at: OffsetDateTime,
    holds: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct OfferPhotoRow {
    offer_id: Uuid,
    catalogue_key: Uuid,
    caption: Option<String>,
    version_widths: Vec<i32>,
    version_heights: Vec<i32>,
}

#[derive(sqlx::FromRow)]
struct AddressRow {
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    block: Option<String>,
    unit: Option<String>,
    floor: Option<i16>,
    condominium_name: Option<String>,
    zip_code: Option<String>,
    district: String,
    city: String,
    state: String,
}

fn category(value: &str) -> Result<Category, UseCaseError> {
    stored("site_listings.category", Category::parse(value))
}

impl CardRow {
    /// `None` without a price or a photo, as an own one that is out may be: there is no page to show.
    fn into_card(self, cover: Option<OfferedPhoto>) -> Result<Option<OfferedCard>, UseCaseError> {
        let (Some(price_cents), Some(cover)) = (self.sale_price_cents, cover) else {
            return Ok(None);
        };
        let category = category(&self.category)?;
        let title = match self.title {
            Some(title) => title,
            None => automatic_title(category, self.bedrooms, &self.district, &self.city),
        };
        Ok(Some(OfferedCard {
            offer_id: self.offer_id,
            captor_workspace_id: self.captor_workspace_id,
            code_number: self.code_number,
            title,
            category,
            state: self.state,
            city: self.city,
            district: self.district,
            is_reserved: self.is_reserved,
            price_cents,
            private_area: self.private_area,
            total_area: self.total_area,
            bedrooms: self.bedrooms,
            suites: self.suites,
            bathrooms: self.bathrooms,
            parking_spaces: self.parking_spaces,
            cover,
        }))
    }
}

impl OfferRow {
    fn into_property(
        self,
        photos: Vec<OfferedPhoto>,
    ) -> Result<Option<OfferedProperty>, UseCaseError> {
        let Some(card) = self.card.into_card(photos.first().cloned())? else {
            return Ok(None);
        };
        let period = self.property_tax_period.as_deref().map(|period| {
            let period = TaxPeriod::parse(period);
            stored("site_listings.property_tax_period", period)
        });
        let property_tax = self.property_tax_cents.zip(period.transpose()?);
        let holds = self.holds.iter();
        let holds = holds.map(|hold| stored("catalogue_offers.hold", OfferedHold::parse(hold)));
        Ok(Some(OfferedProperty {
            card,
            description: self.description,
            accepts_financing: self.accepts_financing == Some(true),
            accepts_exchange: self.accepts_exchange == Some(true),
            condominium_fee_cents: self.condominium_fee_cents,
            property_tax: property_tax.map(|(amount_cents, period)| PropertyTax {
                amount_cents,
                period,
            }),
            rooms: self.rooms,
            floors: self.floors,
            built_in: self.built_in,
            furnished: self.furnished,
            private_bathroom: self.private_bathroom,
            photos,
            offered_on: clock::business_date(self.offered_at),
            holds: holds.collect::<Result<_, _>>()?,
        }))
    }
}

/// Of offers that the gate let through in this same transaction, in the order of each property.
async fn photos_of(
    conn: &mut PgConnection,
    offer_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<OfferedPhoto>>, UseCaseError> {
    let sql = format!(
        "SELECT {PHOTO} FROM properties.catalogue_offer_photos op \
         JOIN properties.site_listing_photos sp ON sp.workspace_id = op.workspace_id \
           AND sp.property_id = op.property_id AND sp.photo_id = op.photo_id \
         JOIN properties.photos ph ON ph.workspace_id = op.workspace_id \
           AND ph.property_id = op.property_id AND ph.id = op.photo_id \
         WHERE op.offer_id = ANY ($1) AND ph.status = 'ready' ORDER BY ph.position"
    );
    let rows: Vec<OfferPhotoRow> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(offer_ids)
        .fetch_all(conn)
        .await?;
    let mut photos: HashMap<Uuid, Vec<OfferedPhoto>> = HashMap::new();
    for row in rows {
        let sizes = row.version_widths.iter().zip(&row.version_heights);
        let sizes = sizes.map(|(width, height)| PhotoVersion {
            width: width.unsigned_abs(),
            height: height.unsigned_abs(),
        });
        photos.entry(row.offer_id).or_default().push(OfferedPhoto {
            catalogue_key: row.catalogue_key,
            caption: row.caption,
            sizes: sizes.filter(|size| size.width <= MAX_PHOTO_WIDTH).collect(),
        });
    }
    Ok(photos)
}

/// The last one, the random id of the offer, favours nobody and keeps the pages apart.
fn order(filter: &OfferedFilter) -> &'static str {
    match (filter.sort, filter.category) {
        (OfferedSort::PriceAsc, _) => "l.sale_price_cents, o.offered_at DESC, o.id",
        (OfferedSort::PriceDesc, _) => "l.sale_price_cents DESC, o.offered_at DESC, o.id",
        (OfferedSort::AreaDesc, Some(_)) => {
            "coalesce(l.private_area, l.total_area) DESC NULLS LAST, o.offered_at DESC, o.id"
        }
        (OfferedSort::AreaDesc, None) | (OfferedSort::Newest, _) => "o.offered_at DESC, o.id",
    }
}

/// One more than what is listed says whether there are more.
fn page_sql(filter: &OfferedFilter) -> String {
    format!(
        "SELECT {CARD} {} AND o.workspace_id <> $1 AND {PLACE} \
         AND ($6::text IS NULL OR l.category = $6) \
         AND ($7::text IS NULL OR properties.search_key(l.district) = properties.search_key($7)) \
         AND ($8::bigint IS NULL OR l.sale_price_cents >= $8) \
         AND ($9::bigint IS NULL OR l.sale_price_cents <= $9) \
         AND ($10::smallint IS NULL OR l.bedrooms >= $10) \
         AND ($11::smallint IS NULL OR l.parking_spaces >= $11) \
         ORDER BY {} LIMIT {}",
        shown(),
        order(filter),
        MAX_OFFERS_LISTED + 1
    )
}

impl PostgresOfferedPropertyRepository {
    /// Of the account, whatever the time zone of the server and of the database.
    fn today(&self) -> Date {
        clock::business_date((self.now)())
    }

    /// The photos are of the same moment as the offers that passed the gate.
    async fn reading(&self) -> Result<Transaction<'static, Postgres>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }
}

#[async_trait]
impl OfferedPropertyRepository for PostgresOfferedPropertyRepository {
    async fn places(
        &self,
        viewer: &CatalogueViewer,
        city: Option<&OfferedCity>,
    ) -> Result<OfferedPlaces, UseCaseError> {
        // shortcut: it passes every offer of the catalogue through the gate, good for some thousands. Before 10,000,
        // read the cities one by one from the index of the city.
        let sql = format!(
            "WITH seen AS (SELECT DISTINCT {PLACES} {} AND o.workspace_id <> $1) \
             SELECT kind, state, name FROM ( \
               SELECT 'city' AS kind, state, min(city) AS name FROM seen GROUP BY state, properties.search_key(city) \
               UNION ALL SELECT 'category', '', category FROM seen l WHERE {PLACE} GROUP BY category \
               UNION ALL SELECT 'district', '', min(district) FROM seen l WHERE {PLACE} AND district <> '' \
                 GROUP BY properties.search_key(district)) place \
             ORDER BY kind, properties.search_key(name), state",
            shown()
        );
        let rows: Vec<(String, String, String)> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(viewer.workspace_id())
            .bind(viewer.captors())
            .bind(self.today())
            .bind(city.map(|city| &city.state))
            .bind(city.map(|city| &city.name))
            .fetch_all(&self.pool)
            .await?;
        let mut places = OfferedPlaces::default();
        for (kind, state, name) in rows {
            match kind.as_str() {
                "city" => places.cities.push(OfferedCity { state, name }),
                "category" => places.categories.push(category(&name)?),
                _ => places.districts.push(name),
            }
        }
        Ok(places)
    }

    async fn page(
        &self,
        viewer: &CatalogueViewer,
        filter: &OfferedFilter,
        page: u32,
    ) -> Result<OfferedPage, UseCaseError> {
        let mut tx = self.reading().await?;
        let mut rows: Vec<CardRow> = sqlx::query_as(AssertSqlSafe(page_sql(filter)))
            .bind(viewer.workspace_id())
            .bind(viewer.captors())
            .bind(self.today())
            .bind(&filter.city.state)
            .bind(&filter.city.name)
            .bind(filter.category.map(Category::as_str))
            .bind(&filter.district)
            .bind(filter.min_price_cents)
            .bind(filter.max_price_cents)
            .bind(filter.min_bedrooms)
            .bind(filter.min_parking_spaces)
            .fetch_all(&mut *tx)
            .await?;
        let has_more = rows.len() > MAX_OFFERS_LISTED;
        rows.truncate(MAX_OFFERS_LISTED);
        let total = u32::try_from(rows.len()).unwrap_or_default();
        let before = OFFERS_PER_PAGE.saturating_mul(page.saturating_sub(1) as usize);
        let rows: Vec<CardRow> = rows
            .into_iter()
            .skip(before)
            .take(OFFERS_PER_PAGE)
            .collect();
        let ids: Vec<Uuid> = rows.iter().map(|row| row.offer_id).collect();
        let mut photos = photos_of(&mut tx, &ids).await?;
        let cards = rows.into_iter().map(|row| {
            let photos = photos.remove(&row.offer_id).unwrap_or_default();
            stored(
                "catalogue_offers.card",
                row.into_card(photos.into_iter().next())?,
            )
        });
        Ok(OfferedPage {
            items: cards.collect::<Result<_, _>>()?,
            total,
            has_more,
        })
    }

    async fn offer(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
    ) -> Result<Option<OfferedProperty>, UseCaseError> {
        let sql = format!("SELECT {CARD}, {DETAILS} {} AND o.id = $4", shown_or_own());
        let mut tx = self.reading().await?;
        let row: Option<OfferRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(viewer.workspace_id())
            .bind(viewer.captors())
            .bind(self.today())
            .bind(offer_id)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(row) = row else { return Ok(None) };
        let mut photos = photos_of(&mut tx, &[offer_id]).await?;
        row.into_property(photos.remove(&offer_id).unwrap_or_default())
    }

    async fn stored_photo(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
        catalogue_key: Uuid,
    ) -> Result<Option<Photo>, UseCaseError> {
        let sql = format!(
            "SELECT {} FROM properties.catalogue_offer_photos named \
             JOIN properties.photos ph ON ph.workspace_id = named.workspace_id \
               AND ph.property_id = named.property_id AND ph.id = named.photo_id \
             WHERE named.offer_id = $4 AND named.catalogue_key = $5 AND ph.status = 'ready' \
             AND EXISTS (SELECT 1 {} AND o.id = named.offer_id)",
            photo_row::COLUMNS,
            shown_or_own()
        );
        let row: Option<PhotoRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(viewer.workspace_id())
            .bind(viewer.captors())
            .bind(self.today())
            .bind(offer_id)
            .bind(catalogue_key)
            .fetch_optional(&self.pool)
            .await?;
        row.map(Photo::try_from).transpose()
    }

    async fn captor_of(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
    ) -> Result<Option<OfferedCaptor>, UseCaseError> {
        let mut found = self.captors_of(viewer, &[offer_id]).await?;
        Ok(found.pop().map(|(_, captor)| captor))
    }

    async fn captors_of(
        &self,
        viewer: &CatalogueViewer,
        offer_ids: &[Uuid],
    ) -> Result<Vec<(Uuid, OfferedCaptor)>, UseCaseError> {
        let sql = format!("SELECT o.id, {CAPTOR} {} AND o.id = ANY ($4)", shown());
        let rows: Vec<(Uuid, Uuid, i32, bool)> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(viewer.workspace_id())
            .bind(viewer.captors())
            .bind(self.today())
            .bind(offer_ids)
            .fetch_all(&self.pool)
            .await?;
        let captor = |(offer_id, workspace_id, code_number, is_reserved)| {
            let captor = OfferedCaptor {
                workspace_id,
                code_number,
                is_reserved,
            };
            (offer_id, captor)
        };
        Ok(rows.into_iter().map(captor).collect())
    }

    async fn address(
        &self,
        viewer: &CatalogueViewer,
        offer_id: Uuid,
        asked_on: Date,
        reader_epoch: i64,
    ) -> Result<Option<OfferedAddress>, UseCaseError> {
        let sql = format!(
            "SELECT {ADDRESS} {} AND o.id = $4 AND {} \
             AND EXISTS (SELECT 1 FROM properties.catalogue_accesses e WHERE e.workspace_id = o.workspace_id \
               AND e.offer_id = o.id AND e.reader_workspace_id = $1 AND e.epoch = $6)",
            shown(),
            had_authorization_since("$5", "$3")
        );
        let row: Option<AddressRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(viewer.workspace_id())
            .bind(viewer.captors())
            .bind(self.today())
            .bind(offer_id)
            .bind(asked_on)
            .bind(reader_epoch)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|row| OfferedAddress {
            street: row.street,
            street_number: row.street_number,
            complement: row.complement,
            block: row.block,
            unit: row.unit,
            floor: row.floor,
            condominium_name: row.condominium_name,
            zip_code: row.zip_code,
            district: row.district,
            city: row.city,
            state: row.state,
        }))
    }
}

#[cfg(test)]
mod tests;
