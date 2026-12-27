use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

pub use super::catalogue_epoch::Cause;
use super::catalogue_epoch::raise_offers;
use super::catalogue_gate::{had_authorization_since, shown};
use super::photo_row::{self, PhotoRow};
use super::postgres_property_repository::{current_authorization, may_be_the_same};
use super::postgres_site_listing_repository::{held, lock_listings, write_copy};
use super::property_row::stored;
use super::site_listing_copy::{close_offers, name_offer_photos};
use super::site_listing_gate::Gate;
use super::write_door::{WriteDoor, lock_property};
use crate::application::repositories::traits::catalogue_desk_repository::{
    CatalogueDeskRepository, DeskFilter, DeskOffer, DeskRow, MAX_OFFERS, OfferAudience,
    OfferChange, OfferHold, OfferToConfirm, OwnProperty,
};
use crate::application::scope::{CatalogueViewer, Writer};
use crate::application::usecases::catalogue_desk::{CatalogueDesk, CatalogueDeskUseCases};
use crate::context::PropertiesContext;
use crate::enterprise::entities::{Photo, automatic_title};
use crate::enterprise::value_objects::{Category, PurposeHold, Status};

const FULL: &str = "O catálogo aceita até 200 imóveis seus.";
const CLOSED: &str =
    "Este imóvel foi removido ou ficou sem os dados do proprietário e não vai ao catálogo.";
const HELD: &str = "Este imóvel está em análise pelo Imobflix e não pode sair do catálogo agora.";
const NOT_FOR_SALE: &str = "Só um imóvel à venda vai ao catálogo.";
const NO_AUTHORIZATION: &str =
    "Este imóvel precisa de uma autorização de venda em vigor, com o arquivo assinado.";

/// The side of the captor, for who puts it behind the catalogue. Who asks also checks that the account takes part.
pub fn catalogue_desk(context: &PropertiesContext) -> CatalogueDeskUseCases {
    let repository = PostgresCatalogueDeskRepository::new(context.write_door());
    CatalogueDeskUseCases::new(&CatalogueDesk {
        site: crate::infra::http::site_listing_desk(context),
        catalogue_desk_repository: Arc::new(repository),
    })
}

pub struct PostgresCatalogueDeskRepository {
    pool: PgPool,
    door: WriteDoor,
}

fn today() -> Date {
    clock::business_date(clock::now())
}

fn no_offer() -> UseCaseError {
    UseCaseError::NotFound("catalogue_offer")
}

/// The properties of the account `$1`, on the day `$2`. The check and the photos are the ones stored in the copy, and
/// not the shortcut that the site has for one that it does not show.
fn desk() -> String {
    let gate = Gate {
        with_the_rest: true,
        today: "$2",
    };
    format!(
        "FROM {} LEFT JOIN properties.catalogue_offers o ON o.workspace_id = p.workspace_id AND o.property_id = p.id \
         LEFT JOIN LATERAL ({}) current ON true \
         CROSS JOIN LATERAL (SELECT sale.is_there AND sale.price_cents IS NOT NULL AS has_price, \
           coalesce(current.id = o.partners_authorization_id AND current.storage_key = o.partners_file_key, false) \
             AS is_confirmed, \
           EXISTS (SELECT 1 FROM properties.photos ph WHERE ph.workspace_id = p.workspace_id \
             AND ph.property_id = p.id AND ph.status = 'ready' AND (l.property_id IS NULL OR EXISTS (SELECT 1 \
               FROM properties.site_listing_photos sp WHERE sp.photo_id = ph.id))) AS has_photo) desk \
         CROSS JOIN LATERAL (SELECT thing.is_on_offer AND sale.is_open AND desk.has_photo \
           AND o.held_at IS NULL AND o.restored_from IS NULL AS is_ready) ready \
         WHERE p.workspace_id = $1 AND thing.is_here",
        gate.joined(),
        current_authorization("'sale'", "$2")
    )
}

const COLUMNS: &str = "p.id AS property_id, p.code_number, l.title, p.category, p.bedrooms, p.city, p.district, \
     p.status, coalesce(l.is_chosen, false) AS is_on_site, coalesce(l.is_checked, false) AS is_checked, \
     desk.has_photo, desk.has_price, desk.is_confirmed, sale.price_cents, sale.held_by, sale.last_day, \
     o.id AS offer_id, o.audience, o.restored_from, o.held_at IS NOT NULL AS is_held, \
     ARRAY(SELECT a.reader_workspace_id FROM properties.catalogue_audiences a WHERE a.offer_id = o.id \
       ORDER BY a.reader_workspace_id) AS readers, coalesce(l.version, 0) AS version";

#[derive(sqlx::FromRow)]
struct Row {
    property_id: Uuid,
    code_number: i32,
    title: Option<String>,
    category: String,
    bedrooms: Option<i16>,
    city: String,
    district: String,
    status: String,
    is_on_site: bool,
    is_checked: bool,
    has_photo: bool,
    has_price: bool,
    is_confirmed: bool,
    price_cents: Option<i64>,
    held_by: Option<String>,
    last_day: Option<Date>,
    offer_id: Option<Uuid>,
    audience: Option<String>,
    restored_from: Option<OffsetDateTime>,
    is_held: bool,
    readers: Vec<Uuid>,
    version: i64,
}

fn read_audience(kind: &str, readers: Vec<Uuid>) -> Result<OfferAudience, UseCaseError> {
    let audience = match kind {
        "everyone" => Some(OfferAudience::Everyone),
        "chosen" => Some(OfferAudience::Chosen(readers)),
        _ => None,
    };
    stored("catalogue_offers.audience", audience)
}

fn columns_of(audience: &OfferAudience) -> (&'static str, &[Uuid]) {
    match audience {
        OfferAudience::Everyone => ("everyone", &[]),
        OfferAudience::Chosen(readers) => ("chosen", readers),
    }
}

impl Row {
    fn holds(&self) -> Result<Vec<OfferHold>, UseCaseError> {
        let status = stored("properties.status", Status::parse(&self.status))?;
        let by_status = match status {
            Status::Sold => Some(OfferHold::Sold),
            Status::Rented => Some(OfferHold::Rented),
            Status::OffMarket => Some(OfferHold::OffMarket),
            Status::Available | Status::Reserved => None,
        };
        let held_by = self.held_by.as_deref();
        let held_by = held_by
            .map(|reason| stored("site_listings.hold", PurposeHold::parse(reason)))
            .transpose()?;
        let by_authorization = match held_by {
            Some(PurposeHold::AuthorizationWithoutFile) => {
                Some(OfferHold::AuthorizationWithoutFile)
            }
            Some(_) => Some(OfferHold::NoAuthorization),
            None if self.offer_id.is_some() && !self.is_confirmed => {
                Some(OfferHold::PartnersNotConfirmed)
            }
            None => None,
        };
        let holds = [
            self.restored_from.map(|_| OfferHold::Restored),
            by_status,
            by_authorization,
            (!self.has_price).then_some(OfferHold::NoPrice),
            (!self.has_photo).then_some(OfferHold::NoPhoto),
            (!self.is_checked).then_some(OfferHold::NotChecked),
            self.is_held.then_some(OfferHold::Held),
        ];
        Ok(holds.into_iter().flatten().collect())
    }

    fn into_row(self, cover: Option<Photo>) -> Result<DeskRow, UseCaseError> {
        let holds = self.holds()?;
        let category = stored("properties.category", Category::parse(&self.category))?;
        let automatic = automatic_title(category, self.bedrooms, &self.district, &self.city);
        let offer = match (self.offer_id, self.audience) {
            (Some(offer_id), Some(kind)) => Some(DeskOffer {
                offer_id,
                audience: read_audience(&kind, self.readers)?,
                restored_from: self.restored_from,
            }),
            _ => None,
        };
        let is_in_force = !holds.contains(&OfferHold::NoAuthorization);
        Ok(DeskRow {
            property_id: self.property_id,
            code_number: self.code_number,
            title: self.title.unwrap_or(automatic),
            cover,
            price_cents: self.price_cents.filter(|_| self.has_price),
            is_reserved: self.status == Status::Reserved.as_str(),
            is_on_site: self.is_on_site,
            offer,
            holds,
            authorization_ends_on: self.last_day.filter(|_| is_in_force),
            version: self.version,
        })
    }
}

/// The first photo of the copy, or of the property while it has none.
async fn covers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
) -> Result<HashMap<Uuid, Photo>, UseCaseError> {
    let sql = format!(
        "SELECT DISTINCT ON (ph.property_id) {} FROM properties.photos ph \
         LEFT JOIN properties.site_listings l ON l.workspace_id = ph.workspace_id AND l.property_id = ph.property_id \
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

async fn with_covers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    rows: Vec<Row>,
) -> Result<Vec<DeskRow>, UseCaseError> {
    let ids: Vec<Uuid> = rows.iter().map(|row| row.property_id).collect();
    let mut covers = covers(conn, workspace_id, &ids).await?;
    rows.into_iter()
        .map(|row| {
            let cover = covers.remove(&row.property_id);
            row.into_row(cover)
        })
        .collect()
}

#[derive(sqlx::FromRow)]
struct HeldOffer {
    id: Uuid,
    audience: String,
    partners_authorization_id: Uuid,
    partners_file_key: String,
    is_waiting: bool,
    is_held: bool,
}

impl HeldOffer {
    /// Offered again, it would be another offer, without the hold of our team (criterion 34).
    fn check_leaving(&self) -> Result<(), UseCaseError> {
        match self.is_held {
            true => Err(UseCaseError::Refused(HELD.into())),
            false => Ok(()),
        }
    }
}

/// The property and its copy are already locked, and nothing is locked after it.
async fn lock_offer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<Option<HeldOffer>, UseCaseError> {
    let offer = sqlx::query_as(
        "SELECT id, audience, partners_authorization_id, partners_file_key, restored_from IS NOT NULL AS is_waiting, \
         held_at IS NOT NULL AS is_held \
         FROM properties.catalogue_offers WHERE workspace_id = $1 AND property_id = $2 FOR UPDATE",
    );
    let offer = offer.bind(workspace_id).bind(property_id);
    Ok(offer.fetch_optional(conn).await?)
}

/// For a write of an offer that does not go through `write_copy`, so another tab finds out.
async fn raise_version(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.site_listings SET version = version + 1 WHERE workspace_id = $1 AND property_id = $2",
    )
    .bind(workspace_id)
    .bind(property_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// What the captor may confirm: the authorization in force for sale, and the key of its signed file.
async fn authorization_to_confirm(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<(Uuid, String), UseCaseError> {
    let sql = format!(
        "SELECT current.id, current.storage_key FROM properties.properties p CROSS JOIN LATERAL ({}) current \
         WHERE p.workspace_id = $1 AND p.id = $2 AND current.storage_key IS NOT NULL \
         AND coalesce(current.ended_on, current.ends_on, $3) >= $3",
        current_authorization("'sale'", "$3")
    );
    let found = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(property_id)
        .bind(today());
    let found = found.fetch_optional(conn).await?;
    found.ok_or_else(|| UseCaseError::Refused(NO_AUTHORIZATION.into()))
}

/// Who saw the offer and does not see it any more loses the address (criterion 29).
async fn write_audience(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    offer: &HeldOffer,
    audience: &OfferAudience,
) -> Result<(), UseCaseError> {
    let (kind, readers) = columns_of(audience);
    if kind == "chosen" {
        let leaving: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.reader_workspace_id FROM properties.catalogue_accesses s \
             WHERE s.workspace_id = $1 AND s.offer_id = $2 AND s.reader_workspace_id <> ALL ($3) \
             AND ($4 OR EXISTS (SELECT 1 FROM properties.catalogue_audiences a \
               WHERE a.offer_id = s.offer_id AND a.reader_workspace_id = s.reader_workspace_id))",
        )
        .bind(workspace_id)
        .bind(offer.id)
        .bind(readers)
        .bind(offer.audience == "everyone")
        .fetch_all(&mut *conn)
        .await?;
        let (offers, cause) = ([offer.id], Cause::Audience);
        raise_offers(conn, workspace_id, &offers, Some(&leaving), cause).await?;
    }
    sqlx::query(
        "DELETE FROM properties.catalogue_audiences \
         WHERE workspace_id = $1 AND offer_id = $2 AND reader_workspace_id <> ALL ($3)",
    )
    .bind(workspace_id)
    .bind(offer.id)
    .bind(readers)
    .execute(&mut *conn)
    .await?;
    add_readers(conn, workspace_id, offer.id, readers).await?;
    sqlx::query(
        "UPDATE properties.catalogue_offers SET audience = $3, version = version + 1 \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(offer.id)
    .bind(kind)
    .execute(conn)
    .await?;
    Ok(())
}

async fn add_readers(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    offer_id: Uuid,
    readers: &[Uuid],
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO properties.catalogue_audiences (offer_id, workspace_id, reader_workspace_id) \
         SELECT $2, $1, reader FROM unnest($3::uuid[]) AS reader ON CONFLICT DO NOTHING",
    )
    .bind(workspace_id)
    .bind(offer_id)
    .bind(readers)
    .execute(conn)
    .await?;
    Ok(())
}

/// The copy is already written, and `lock_listings` holds the limit of the account.
async fn insert_offer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    change: &OfferChange,
    audience: &OfferAudience,
) -> Result<(), UseCaseError> {
    let property_id = change.copy.property_id;
    // A removed one has an offer only while it is held: nobody could free its place, and it is still the same property.
    let sql = format!(
        "SELECT p.purpose IN ('sale', 'sale_and_rent'), \
         (SELECT count(*) FROM properties.catalogue_offers c JOIN properties.properties o \
            ON o.workspace_id = c.workspace_id AND o.id = c.property_id \
            WHERE c.workspace_id = $1 AND o.deleted_at IS NULL), \
         EXISTS (SELECT 1 FROM properties.catalogue_offers c JOIN properties.properties o \
            ON o.workspace_id = c.workspace_id AND o.id = c.property_id \
            WHERE c.workspace_id = $1 AND c.held_at IS NOT NULL AND {}) \
         FROM properties.properties p WHERE p.workspace_id = $1 AND p.id = $2",
        may_be_the_same()
    );
    let (is_for_sale, offers, is_held): (bool, i64, bool) = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(property_id)
        .fetch_one(&mut *conn)
        .await?;
    if !is_for_sale {
        return Err(UseCaseError::Refused(NOT_FOR_SALE.into()));
    }
    if is_held {
        return Err(UseCaseError::Refused(HELD.into()));
    }
    if usize::try_from(offers).is_ok_and(|offers| offers >= MAX_OFFERS) {
        return Err(UseCaseError::Refused(FULL.into()));
    }
    let (authorization_id, file_key) =
        authorization_to_confirm(conn, workspace_id, property_id).await?;
    if !change.confirms_partners {
        return Err(UseCaseError::validation(
            "confirms_partners",
            "Confirme na autorização assinada antes de pôr no catálogo.",
        ));
    }
    let offer_id = Uuid::now_v7();
    let (kind, readers) = columns_of(audience);
    sqlx::query(
        "INSERT INTO properties.catalogue_offers (id, workspace_id, property_id, audience, \
         partners_authorization_id, partners_file_key, partners_confirmed_at, partners_confirmed_by_member_id, \
         offered_at, offered_by_member_id, version) VALUES ($1, $2, $3, $4, $5, $6, now(), $7, now(), $7, 1)",
    )
    .bind(offer_id)
    .bind(workspace_id)
    .bind(property_id)
    .bind(kind)
    .bind(authorization_id)
    .bind(file_key)
    .bind(change.copy.member_id)
    .execute(&mut *conn)
    .await?;
    add_readers(conn, workspace_id, offer_id, readers).await?;
    name_offer_photos(conn, workspace_id, property_id).await
}

/// Only another authorization, or another file, changes something: the owner agreed under the other one, so the
/// addresses released by it end.
async fn confirm_partners(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    change: &OfferChange,
    offer: &HeldOffer,
) -> Result<(), UseCaseError> {
    let (authorization_id, file_key) =
        authorization_to_confirm(conn, workspace_id, change.copy.property_id).await?;
    if authorization_id == offer.partners_authorization_id && file_key == offer.partners_file_key {
        return Ok(());
    }
    sqlx::query(
        "UPDATE properties.catalogue_offers SET partners_authorization_id = $3, partners_file_key = $4, \
         partners_confirmed_at = now(), partners_confirmed_by_member_id = $5, version = version + 1 \
         WHERE workspace_id = $1 AND id = $2",
    )
    .bind(workspace_id)
    .bind(offer.id)
    .bind(authorization_id)
    .bind(file_key)
    .bind(change.copy.member_id)
    .execute(&mut *conn)
    .await?;
    let cause = Cause::AuthorizationOrOwner;
    raise_offers(conn, workspace_id, &[offer.id], None, cause).await
}

impl PostgresCatalogueDeskRepository {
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

#[async_trait]
impl CatalogueDeskRepository for PostgresCatalogueDeskRepository {
    async fn rows(
        &self,
        workspace_id: Uuid,
        filter: &DeskFilter,
        code_number: Option<i32>,
        page: PageRequest,
    ) -> Result<(Vec<DeskRow>, u64), UseCaseError> {
        let mut tx = self.reading().await?;
        let filtered = format!(
            "{} AND (o.id IS NOT NULL) = $3 AND (o.id IS NOT NULL OR sale.is_there) AND (NOT $4 OR ready.is_ready) \
             AND ($5::text IS NULL OR p.code_number = $6 \
               OR strpos(properties.search_key(coalesce(l.title, '') || ' ' || p.title), \
                 (SELECT properties.search_key($5))) > 0)",
            desk()
        );
        macro_rules! bound {
            ($query:expr) => {
                $query
                    .bind(workspace_id)
                    .bind(today())
                    .bind(filter.is_offered)
                    .bind(filter.only_ready)
                    .bind(&filter.search)
                    .bind(code_number)
            };
        }
        let total = format!("SELECT count(*) {filtered}");
        let total: i64 = bound!(sqlx::query_scalar(AssertSqlSafe(total)))
            .fetch_one(&mut *tx)
            .await?;
        // The ones that others see now, and then the ones that are out.
        let sql = format!(
            "SELECT {COLUMNS} {filtered} \
             ORDER BY (ready.is_ready AND desk.is_confirmed AND l.is_checked) IS TRUE DESC, \
             o.offered_at DESC NULLS LAST, p.code_number DESC LIMIT $7 OFFSET $8"
        );
        let rows: Vec<Row> = bound!(sqlx::query_as(AssertSqlSafe(sql)))
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *tx)
            .await?;
        let rows = with_covers(&mut tx, workspace_id, rows).await?;
        Ok((rows, u64::try_from(total).unwrap_or_default()))
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        property_ids: &[Uuid],
    ) -> Result<Vec<DeskRow>, UseCaseError> {
        let mut tx = self.reading().await?;
        let sql = format!(
            "SELECT {COLUMNS} {} AND p.id = ANY ($3) ORDER BY array_position($3, p.id)",
            desk()
        );
        let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today())
            .bind(property_ids)
            .fetch_all(&mut *tx)
            .await?;
        with_covers(&mut tx, workspace_id, rows).await
    }

    async fn has_askers(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let has_askers = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.catalogue_offers o \
             JOIN properties.catalogue_accesses s ON s.workspace_id = o.workspace_id AND s.offer_id = o.id \
             WHERE o.workspace_id = $1 AND o.property_id = $2)",
        );
        let has_askers = has_askers.bind(workspace_id).bind(property_id);
        Ok(has_askers.fetch_one(&self.pool).await?)
    }

    async fn of_codes(
        &self,
        workspace_id: Uuid,
        code_numbers: &[i32],
    ) -> Result<Vec<OwnProperty>, UseCaseError> {
        let found: Vec<(Uuid, i32, String)> = sqlx::query_as(
            "SELECT id, code_number, title FROM properties.properties \
             WHERE workspace_id = $1 AND code_number = ANY ($2) AND deleted_at IS NULL AND anonymized_at IS NULL \
             AND transferred_at IS NULL ORDER BY code_number",
        )
        .bind(workspace_id)
        .bind(code_numbers)
        .fetch_all(&self.pool)
        .await?;
        let found = found
            .into_iter()
            .map(|(property_id, code_number, title)| OwnProperty {
                property_id,
                code_number,
                title,
            });
        Ok(found.collect())
    }

    async fn count_waiting(&self, workspace_id: Uuid) -> Result<u32, UseCaseError> {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.catalogue_offers o \
             JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
             WHERE o.workspace_id = $1 AND o.restored_from IS NOT NULL AND p.deleted_at IS NULL",
        )
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(u32::try_from(waiting).unwrap_or_default())
    }

    async fn save(
        &self,
        writer: &Writer<'_>,
        change: OfferChange,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let (copy, is_on_site) = (&change.copy, change.is_on_site);
        let property_id = copy.property_id;
        let mut tx = self.door.open(writer.actor).await?;
        if lock_property(&mut tx, writer, property_id).await?.is_closed {
            return Err(UseCaseError::Refused(CLOSED.into()));
        }
        lock_listings(&mut tx, workspace_id).await?;
        held(&mut tx, workspace_id, property_id, copy.version).await?;
        let offer = lock_offer(&mut tx, workspace_id, property_id).await?;
        match (&offer, &change.audience) {
            (Some(offer), Some(audience)) => {
                write_copy(&mut tx, workspace_id, copy, is_on_site, true).await?;
                write_audience(&mut tx, workspace_id, offer, audience).await?;
                if change.confirms_partners {
                    confirm_partners(&mut tx, workspace_id, &change, offer).await?;
                }
            }
            (None, Some(audience)) => {
                write_copy(&mut tx, workspace_id, copy, is_on_site, false).await?;
                insert_offer(&mut tx, workspace_id, &change, audience).await?;
            }
            (offer, None) => {
                if let Some(offer) = offer {
                    offer.check_leaving()?;
                }
                close_offers(&mut tx, workspace_id, &[property_id]).await?;
                write_copy(&mut tx, workspace_id, copy, is_on_site, false).await?;
            }
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn take_out(
        &self,
        writer: &Writer<'_>,
        property_id: Uuid,
        version: i64,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let workspace_id = writer.actor.workspace_id();
        let mut tx = self.door.open(writer.actor).await?;
        lock_property(&mut tx, writer, property_id).await?;
        held(&mut tx, workspace_id, property_id, version).await?;
        let offer = lock_offer(&mut tx, workspace_id, property_id).await?;
        if let Some(offer) = offer {
            offer.check_leaving()?;
            close_offers(&mut tx, workspace_id, &[property_id]).await?;
            raise_version(&mut tx, workspace_id, property_id).await?;
            outbox::publish(&mut tx, &audit).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn confirm(
        &self,
        offers: &[OfferToConfirm<'_>],
        audience: &OfferAudience,
    ) -> Result<(), UseCaseError> {
        let Some(first) = offers.first() else {
            return Ok(());
        };
        let workspace_id = first.writer.actor.workspace_id();
        let mut tx = self.door.open(first.writer.actor).await?;
        // All of each kind before the next one, in the order of ADR 0004.
        for offer in offers {
            lock_property(&mut tx, &offer.writer, offer.property_id).await?;
        }
        for offer in offers {
            held(&mut tx, workspace_id, offer.property_id, offer.version).await?;
        }
        let mut waiting = Vec::with_capacity(offers.len());
        for offer in offers {
            let locked = lock_offer(&mut tx, workspace_id, offer.property_id).await?;
            waiting.push((offer, locked.ok_or_else(no_offer)?));
        }
        let is_to_everyone = *audience == OfferAudience::Everyone;
        if is_to_everyone && waiting.iter().any(|(_, held)| held.audience != "everyone") {
            return Err(UseCaseError::validation(
                "offers",
                "Um destes imóveis é só para quem você escolheu. Confirme esse sozinho.",
            ));
        }
        for (offer, held) in waiting.iter().filter(|(_, held)| held.is_waiting) {
            if !is_to_everyone {
                write_audience(&mut tx, workspace_id, held, audience).await?;
            }
            sqlx::query(
                "UPDATE properties.catalogue_offers SET restored_from = NULL, version = version + 1 \
                 WHERE workspace_id = $1 AND id = $2",
            )
            .bind(workspace_id)
            .bind(held.id)
            .execute(&mut *tx)
            .await?;
            raise_version(&mut tx, workspace_id, offer.property_id).await?;
            outbox::publish(&mut tx, &offer.audit).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

/// The number of one reader in one offer, for the request that keeps it (criterion 29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessNumber {
    pub epoch: i64,
    /// Of the last time that it went up.
    pub cause: Option<Cause>,
    /// The authorization confirmed was the one that counted on every day since the one asked about, in force or not.
    pub had_authorization: bool,
}

/// An offer in the catalogue now, for the copy of the data of who offered it.
#[derive(sqlx::FromRow)]
pub struct OfferMade {
    pub member_id: Uuid,
    pub code_number: i32,
    pub audience: String,
    pub offered_at: OffsetDateTime,
}

/// `member_ids`: the memberships of one person.
pub async fn offers_made_by(
    pool: &PgPool,
    member_ids: &[Uuid],
) -> Result<Vec<OfferMade>, UseCaseError> {
    let made = sqlx::query_as(
        "SELECT o.offered_by_member_id AS member_id, p.code_number, o.audience, o.offered_at \
         FROM properties.catalogue_offers o \
         JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE o.offered_by_member_id = ANY ($1) ORDER BY o.offered_at",
    );
    Ok(made.bind(member_ids).fetch_all(pool).await?)
}

/// Makes the line of who asks, or reads the one that is there, of an offer that this account sees now.
pub async fn open_access(
    pool: &PgPool,
    viewer: &CatalogueViewer,
    offer_id: Uuid,
) -> Result<i64, UseCaseError> {
    let mut tx = pool.begin().await?;
    // First, and alone: whoever is changing the offer ends before, and the next statement sees what it is now.
    sqlx::query("SELECT 1 FROM properties.catalogue_offers WHERE id = $1 FOR KEY SHARE")
        .bind(offer_id)
        .execute(&mut *tx)
        .await?;
    let sql = format!(
        "SELECT o.workspace_id {} AND o.id = $4 AND o.workspace_id <> $1",
        shown()
    );
    let captor: Option<Uuid> = sqlx::query_scalar(AssertSqlSafe(sql))
        .bind(viewer.workspace_id())
        .bind(viewer.captors())
        .bind(today())
        .bind(offer_id)
        .fetch_optional(&mut *tx)
        .await?;
    let captor = captor.ok_or_else(no_offer)?;
    sqlx::query(
        "INSERT INTO properties.catalogue_accesses (offer_id, workspace_id, reader_workspace_id, epoch) \
         VALUES ($1, $2, $3, 0) ON CONFLICT DO NOTHING",
    )
    .bind(offer_id)
    .bind(captor)
    .bind(viewer.workspace_id())
    .execute(&mut *tx)
    .await?;
    let epoch = sqlx::query_scalar(
        "SELECT epoch FROM properties.catalogue_accesses WHERE offer_id = $1 AND reader_workspace_id = $2",
    );
    let epoch = epoch.bind(offer_id).bind(viewer.workspace_id());
    let epoch = epoch.fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(epoch)
}

/// `None` when the offer was closed, or when this account never asked.
pub async fn access_number(
    pool: &PgPool,
    offer_id: Uuid,
    reader_workspace_id: Uuid,
    asked_on: Date,
) -> Result<Option<AccessNumber>, UseCaseError> {
    let sql = format!(
        "SELECT s.epoch, s.epoch_cause, {} FROM properties.catalogue_accesses s \
         JOIN properties.catalogue_offers o ON o.workspace_id = s.workspace_id AND o.id = s.offer_id \
         JOIN properties.properties p ON p.workspace_id = o.workspace_id AND p.id = o.property_id \
         WHERE s.offer_id = $1 AND s.reader_workspace_id = $2",
        had_authorization_since("$3", "$4")
    );
    let row: Option<(i64, Option<String>, bool)> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(offer_id)
        .bind(reader_workspace_id)
        .bind(asked_on)
        .bind(today())
        .fetch_optional(pool)
        .await?;
    let Some((epoch, cause, had_authorization)) = row else {
        return Ok(None);
    };
    let cause = cause.as_deref();
    let cause = cause.map(|cause| stored("catalogue_accesses.epoch_cause", Cause::parse(cause)));
    Ok(Some(AccessNumber {
        epoch,
        cause: cause.transpose()?,
        had_authorization,
    }))
}

#[cfg(test)]
mod tests;
