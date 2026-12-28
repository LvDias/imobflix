use std::collections::{HashMap, HashSet};

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::captor_notice::{Told, tell_captor};
use super::catalogue_epoch;
use super::ownership;
use super::postgres_rental_repository::has_rental_in_force;
use super::postgres_side_request_repository::cancel_open;
use super::property_row::{DATA_COLUMNS, PropertyRow, bind_data, columns, placeholders, stored};
use super::seen_by::{bind_seen, seen as seen_by};
use super::site_listing_copy;
use super::write_door::{WriteDoor, lock_in_agency, lock_property};
use crate::application::repositories::traits::{
    AddressMatch, ArrivalToReview, AuthorizationFilter, CapturedProperty, HistoryEvent,
    HistoryLine, PricedLine, PropertyAddress, PropertyChange, PropertyFilter, PropertyGroup,
    PropertyRepository, PropertySort, ReferralReason, RemovedProperty, StatePlaces, StoredProperty,
};
use crate::application::scope::{Scope, SeenBy, Writer};
use crate::enterprise::entities::{
    NOT_REMOVED_NOW, PriceChange, Property, PropertyRecord, RENTAL_IN_FORCE, noticed_until,
    property_code,
};
use crate::enterprise::value_objects::{
    ArrivedAuthorization, BelongsTo, Category, HistoryKind, PriceKind, Section, Status,
};

pub(super) const MATCH_LIMIT: i64 = 5;
const PRICE: &str = "CASE WHEN $3::text = 'rent' THEN p.rent_cents ELSE p.sale_price_cents END";
const AREA: &str = "coalesce(p.private_area, p.total_area * \
     CASE WHEN p.category IN ('smallholding', 'country_place', 'farm') THEN 10000 ELSE 1 END)";
const HISTORY: &str = "SELECT id, kind, from_status, to_status, sections, NULL::text AS price_kind, \
     NULL::bigint AS from_cents, NULL::bigint AS to_cents, changed_by_member_id, changed_at, \
     referral_reason, referrer_ids FROM properties.history WHERE workspace_id = $1 AND property_id = $2 \
     UNION ALL SELECT id, 'price_changed', NULL, NULL, '{}'::text[], kind, from_cents, to_cents, \
     changed_by_member_id, changed_at, NULL, NULL \
     FROM properties.price_changes WHERE workspace_id = $1 AND property_id = $2";

pub struct PostgresPropertyRepository {
    pool: PgPool,
    door: WriteDoor,
}

impl PostgresPropertyRepository {
    pub fn new(door: impl Into<WriteDoor>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
        }
    }

    async fn find_one(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        is_removed: bool,
    ) -> Result<Option<StoredProperty>, UseCaseError> {
        let sql = format!(
            "SELECT {} FROM properties.properties p WHERE p.workspace_id = $1 AND p.id = $2 \
             AND p.transferred_at IS NULL AND (p.deleted_at IS NOT NULL) = $3 AND NOT ($3 AND p.anonymized_at IS NOT NULL)",
            columns()
        );
        let row: Option<PropertyRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .bind(is_removed)
            .fetch_optional(&self.pool)
            .await?;
        row.map(TryInto::try_into).transpose()
    }
}

#[derive(sqlx::FromRow)]
struct HistoryRow {
    kind: String,
    from_status: Option<String>,
    to_status: Option<String>,
    sections: Vec<String>,
    price_kind: Option<String>,
    from_cents: Option<i64>,
    to_cents: Option<i64>,
    changed_by_member_id: Option<Uuid>,
    changed_at: OffsetDateTime,
    referral_reason: Option<String>,
    referrer_ids: Option<Vec<Uuid>>,
}

impl HistoryRow {
    fn price(&self) -> Result<PriceChange, UseCaseError> {
        let kind = self.price_kind.as_deref().and_then(PriceKind::parse);
        Ok(PriceChange {
            kind: stored("price_changes.kind", kind)?,
            from_cents: self.from_cents,
            to_cents: self.to_cents,
        })
    }

    fn event(&self) -> Result<HistoryEvent, UseCaseError> {
        let status = |value: &Option<String>| {
            let status = value.as_deref();
            status
                .map(|status| stored("history.status", Status::parse(status)))
                .transpose()
        };
        if self.price_kind.is_some() {
            return Ok(HistoryEvent::PriceChanged(self.price()?));
        }
        Ok(
            match stored("history.kind", HistoryKind::parse(&self.kind))? {
                HistoryKind::Registered => HistoryEvent::Registered,
                HistoryKind::Removed => HistoryEvent::Removed,
                HistoryKind::Restored => HistoryEvent::Restored,
                HistoryKind::Arrived => HistoryEvent::Arrived,
                HistoryKind::StatusChanged => HistoryEvent::StatusChanged {
                    from: status(&self.from_status)?,
                    to: status(&self.to_status)?,
                },
                HistoryKind::Updated => HistoryEvent::Updated(
                    self.sections
                        .iter()
                        .map(|value| stored("history.sections", Section::parse(value)))
                        .collect::<Result<_, _>>()?,
                ),
            },
        )
    }
}

async fn record_prices(
    conn: &mut PgConnection,
    prices: Vec<PriceChange>,
    property: &PropertyRecord,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    for price in prices {
        sqlx::query(
            "INSERT INTO properties.price_changes (id, workspace_id, property_id, kind, \
             from_cents, to_cents, changed_by_member_id, changed_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, now())",
        )
        .bind(Uuid::now_v7())
        .bind(property.workspace_id)
        .bind(property.id)
        .bind(price.kind.as_str())
        .bind(price.from_cents)
        .bind(price.to_cents)
        .bind(member_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

async fn record_event(
    conn: &mut PgConnection,
    kind: HistoryKind,
    before: &Property,
    after: &Property,
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    let sections = before.data().changed_sections(after.data());
    if kind == HistoryKind::Updated && sections.is_empty() {
        return Ok(());
    }
    let statuses = (kind == HistoryKind::StatusChanged)
        .then(|| [before, after].map(|property| property.record().status));
    insert_event(
        conn,
        kind,
        statuses,
        &sections,
        after.record(),
        Some(member_id),
    )
    .await
}

/// Locks the property and takes the next version, or refuses when someone else took it.
pub(super) async fn touch(
    conn: &mut PgConnection,
    expected_version: i64,
    after: &PropertyRecord,
) -> Result<(), UseCaseError> {
    let written = sqlx::query(
        "UPDATE properties.properties SET version = $4, updated_at = now() \
         WHERE workspace_id = $1 AND id = $2 AND version = $3 AND deleted_at IS NULL \
         AND leaving_since IS NULL",
    )
    .bind(after.workspace_id)
    .bind(after.id)
    .bind(expected_version)
    .bind(after.version)
    .execute(conn)
    .await?;
    match written.rows_affected() {
        0 => Err(UseCaseError::Conflict("property".into())),
        _ => Ok(()),
    }
}

pub(super) async fn insert_event(
    conn: &mut PgConnection,
    kind: HistoryKind,
    statuses: Option<[Status; 2]>,
    sections: &[Section],
    property: &PropertyRecord,
    member_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO properties.history (id, workspace_id, property_id, kind, from_status, \
         to_status, sections, changed_by_member_id, changed_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now())",
    )
    .bind(Uuid::now_v7())
    .bind(property.workspace_id)
    .bind(property.id)
    .bind(kind.as_str())
    .bind(statuses.map(|[from, _]| from.as_str()))
    .bind(statuses.map(|[_, to]| to.as_str()))
    .bind(
        sections
            .iter()
            .map(|section| section.as_str())
            .collect::<Vec<_>>(),
    )
    .bind(member_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The one that counts is the one of `situations`: the last to start of the ones that started. Of the property `p`, for
/// the `kind` of price.
pub(super) fn current_authorization(kind: &str, today: &str) -> String {
    format!(
        "SELECT a.id, a.ends_on, a.ended_on, a.storage_key FROM properties.authorizations a \
         WHERE a.workspace_id = p.workspace_id AND a.property_id = p.id \
         AND a.purpose IN ({kind}, 'sale_and_rent') AND a.starts_on <= {today} \
         ORDER BY a.starts_on DESC, a.created_at DESC, a.id DESC LIMIT 1"
    )
}

fn authorized() -> String {
    format!(
        "EXISTS (SELECT 1 FROM (VALUES ('sale'), ('rent')) AS kind (name) \
         LEFT JOIN LATERAL ({}) current ON true \
         WHERE p.purpose IN (kind.name, 'sale_and_rent') AND ($3::text IS NULL OR kind.name = $3) \
         AND CASE $13 \
         WHEN 'in_force' THEN current.id IS NOT NULL \
         AND coalesce(current.ended_on, current.ends_on, $14) >= $14 \
         WHEN 'expiring' THEN current.ended_on IS NULL AND current.ends_on <= $15 \
         ELSE current.id IS NULL OR current.ended_on < $14 END)",
        current_authorization("kind.name", "$14")
    )
}

fn authorization_filter(filter: AuthorizationFilter) -> &'static str {
    match filter {
        AuthorizationFilter::InForce => "in_force",
        AuthorizationFilter::Expiring => "expiring",
        AuthorizationFilter::Missing => "missing",
    }
}

/// Whether the property `p` has the address of these: a number, a complement, a street, a block and a unit. A
/// street, a block or a unit that only one of them has does not tell them apart.
fn same_address([number, complement, street, block, unit]: [&str; 5]) -> String {
    let same_when_both_have = |column: &str, other: &str| {
        format!(
            "coalesce(properties.search_key(p.{column}) = properties.search_key({other}), TRUE)"
        )
    };
    // Elsewhere the postal code already is of one street, which two people write in two ways.
    format!(
        "properties.search_key(p.street_number) = properties.search_key({number}) \
         AND properties.search_key(coalesce(p.complement, '')) \
             = properties.search_key(coalesce({complement}, '')) \
         AND (p.zip_code NOT LIKE '%000' OR {}) AND {} AND {}",
        same_when_both_have("street", street),
        same_when_both_have("block", block),
        same_when_both_have("unit", unit),
    )
}

const OF_ANOTHER: [&str; 5] = [
    "o.street_number",
    "o.complement",
    "o.street",
    "o.block",
    "o.unit",
];

/// Whether `o`, of the same account, may be the same property as `p`.
pub(super) fn may_be_the_same() -> String {
    format!(
        "(o.registry_number_hash = p.registry_number_hash OR o.zip_code = p.zip_code AND {})",
        same_address(OF_ANOTHER)
    )
}

/// Another property `o` that may be the same as `p`, among the seen ones, whose reach is `${first}`.
fn repeated(first: usize) -> String {
    format!(
        "FROM properties.properties o WHERE o.workspace_id = p.workspace_id \
         AND o.deleted_at IS NULL AND o.id <> p.id AND ({}) AND {}",
        seen_by("o", first),
        may_be_the_same()
    )
}

/// The ids of all the ones that have another, for the whole account at once: a town may have a single postal
/// code, and each property would read all the others. In two queries, because an OR takes no hash.
fn all_repeated(first: usize) -> String {
    let seen = seen_by("o", first);
    let pairs = format!(
        "SELECT p.id FROM properties.properties p JOIN properties.properties o \
         ON o.workspace_id = p.workspace_id AND o.id <> p.id \
         WHERE p.workspace_id = $1 AND p.deleted_at IS NULL AND o.deleted_at IS NULL AND ({seen})"
    );
    format!(
        "{pairs} AND o.registry_number_hash = p.registry_number_hash \
         UNION {pairs} AND o.zip_code = p.zip_code AND {}",
        same_address(OF_ANOTHER)
    )
}

/// The owners are found only where `Access::Everything` is: of the reaches, `team` alone has less.
fn filtered() -> String {
    format!(
        "FROM properties.properties p WHERE p.workspace_id = $1 AND p.deleted_at IS NULL \
         AND ($2::text IS NULL OR p.code_number = $4 \
              OR strpos(p.search_text, (SELECT properties.search_key($2))) > 0 \
              OR strpos(properties.search_key(p.district || ' ' || p.city), \
                        (SELECT properties.search_key($2))) > 0 \
              OR $2 ~ '[0-9]' AND strpos('im-' || lpad(p.code_number::text, \
                        greatest(4, length(p.code_number::text)), '0'), lower($2)) > 0 \
              OR p.id IN (SELECT w.property_id FROM properties.owners w \
                          WHERE w.workspace_id = $1 AND w.contact_id = ANY ($24::uuid[])) \
                 AND ($17 <> 'team' OR p.captor_member_id = $18::uuid AND p.leaving_since IS NULL)) \
         AND ($3::text IS NULL OR p.purpose IN ($3, 'sale_and_rent')) \
         AND p.status = ANY ($5::text[]) \
         AND ($6::text IS NULL OR p.category = $6) \
         AND ($7::text IS NULL OR p.state = $7) \
         AND ($8::text IS NULL \
              OR properties.search_key(p.city) = (SELECT properties.search_key($8))) \
         AND ($9::text IS NULL \
              OR properties.search_key(p.district) = (SELECT properties.search_key($9))) \
         AND ($10::bigint IS NULL OR {PRICE} >= $10) \
         AND ($11::bigint IS NULL OR {PRICE} <= $11) \
         AND ($12::smallint IS NULL OR p.bedrooms >= $12) \
         AND ($13::text IS NULL OR {}) \
         AND NOT ($16 AND p.anonymized_at IS NOT NULL) \
         AND ($19::text IS NULL OR p.belongs_to = $19) \
         AND p.captor_member_id = ALL ($20::uuid[]) \
         AND (NOT $21 OR p.id IN ({})) \
         AND NOT ($22 AND p.captor_member_id IS NOT NULL) \
         AND (NOT $23 OR p.id IN (SELECT a.property_id FROM properties.arrivals a \
              WHERE a.workspace_id = $1 AND a.reviewed_at IS NULL)) AND {}",
        authorized(),
        all_repeated(17),
        seen_by("p", 17)
    )
}

fn order(sort: PropertySort) -> String {
    let (key, direction) = match sort {
        PropertySort::Updated => ("p.updated_at", "DESC"),
        PropertySort::PriceAsc => (PRICE, "ASC"),
        PropertySort::PriceDesc => (PRICE, "DESC"),
        PropertySort::AreaAsc => (AREA, "ASC"),
        PropertySort::AreaDesc => (AREA, "DESC"),
    };
    format!("ORDER BY {key} {direction} NULLS LAST, p.id DESC")
}

macro_rules! bind_filter {
    ($query:expr, $seen:expr, $filter:expr) => {{
        let today = clock::business_date(clock::now());
        $query
            .bind($seen.workspace_id)
            .bind(&$filter.text)
            .bind($filter.purpose.map(PriceKind::as_str))
            .bind($filter.code_number)
            .bind(
                $filter
                    .statuses
                    .iter()
                    .map(|status| status.as_str())
                    .collect::<Vec<_>>(),
            )
            .bind($filter.category.map(Category::as_str))
            .bind(&$filter.state)
            .bind(&$filter.city)
            .bind(&$filter.district)
            .bind($filter.price_from)
            .bind($filter.price_to)
            .bind($filter.bedrooms_from)
            .bind($filter.authorization.map(authorization_filter))
            .bind(today)
            .bind(noticed_until(today))
            .bind($filter.without_anonymized)
            .bind($seen.reach.as_str())
            .bind($seen.member_id)
            .bind($filter.belongs_to.map(BelongsTo::as_str))
            .bind(&$filter.captor_member_ids)
            .bind($filter.may_be_repeated)
            .bind($filter.without_captor)
            .bind($filter.new_arrivals)
            .bind(&$filter.owner_ids)
    }};
}

/// `table` has the state, the city and the district.
pub(super) fn places_sql(table: &str, condition: &str) -> String {
    format!(
        "SELECT state, min(city), array_agg(district ORDER BY district_key) \
         FROM (SELECT state, properties.search_key(city) AS city_key, min(city) AS city, \
               properties.search_key(district) AS district_key, min(district) AS district \
               FROM {table} WHERE workspace_id = $1 AND deleted_at IS NULL AND {condition} \
               GROUP BY state, city_key, district_key) AS place \
         GROUP BY state, city_key ORDER BY state, city_key"
    )
}

pub(super) fn places(rows: Vec<(String, String, Vec<String>)>) -> Vec<StatePlaces> {
    rows.into_iter()
        .map(|(state, city, districts)| StatePlaces {
            state,
            city,
            districts,
        })
        .collect()
}

pub(super) async fn next_code(
    conn: &mut PgConnection,
    workspace_id: Uuid,
) -> Result<i32, UseCaseError> {
    Ok(sqlx::query_scalar(
        "INSERT INTO properties.code_counters AS counter (workspace_id, last_number) \
         VALUES ($1, 1) ON CONFLICT (workspace_id) \
         DO UPDATE SET last_number = counter.last_number + 1 RETURNING last_number",
    )
    .bind(workspace_id)
    .fetch_one(conn)
    .await?)
}

#[async_trait]
impl PropertyRepository for PostgresPropertyRepository {
    async fn register(
        &self,
        actor: &Actor,
        property: &Property,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let record_ = property.record();
        let mut tx = self.door.open(actor).await?;
        let code_number = next_code(&mut tx, record_.workspace_id).await?;
        let sql = format!(
            "INSERT INTO properties.properties (workspace_id, id, action_id, code_number, \
             registered_by_member_id, status, belongs_to, captor_member_id, version, created_at, \
             updated_at, {}) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 1, now(), now(), {}) \
             ON CONFLICT (workspace_id, action_id) DO NOTHING",
            DATA_COLUMNS.join(", "),
            placeholders(9)
        );
        let listing = record_.listing.as_ref();
        let query = sqlx::query(AssertSqlSafe(sql))
            .bind(record_.workspace_id)
            .bind(record_.id)
            .bind(action_id)
            .bind(code_number)
            .bind(record_.registered_by_member_id)
            .bind(record_.status.as_str())
            .bind(listing.map(|listing| listing.belongs_to.as_str()))
            .bind(listing.and_then(|listing| listing.captor_member_id));
        let inserted = bind_data!(query, property.data()).execute(&mut *tx).await?;
        if inserted.rows_affected() == 0 {
            tx.rollback().await?;
            let first: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM properties.properties WHERE workspace_id = $1 AND action_id = $2 \
                 AND ($3::uuid IS NULL OR registered_by_member_id = $3)",
            )
            .bind(record_.workspace_id)
            .bind(action_id)
            .bind(actor.agency_member_id())
            .fetch_optional(&self.pool)
            .await?;
            return first.ok_or(UseCaseError::NotFound("property"));
        }
        let member_id = record_.registered_by_member_id;
        let kind = HistoryKind::Registered;
        record_event(&mut tx, kind, property, property, member_id).await?;
        let prices = property.data().informed_prices();
        record_prices(&mut tx, prices, record_, member_id).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(record_.id)
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<StoredProperty>, UseCaseError> {
        self.find_one(workspace_id, id, false).await
    }

    async fn find_removed(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Property>, UseCaseError> {
        let found = self.find_one(workspace_id, id, true).await?;
        Ok(found.map(|stored| stored.property))
    }

    async fn has_rental_in_force(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        has_rental_in_force(&mut conn, workspace_id, id).await
    }

    async fn has_pending_money(&self, workspace_id: Uuid, id: Uuid) -> Result<bool, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        ownership::has_pending_money(&mut conn, workspace_id, id).await
    }

    async fn save(&self, actor: &Actor, change: PropertyChange) -> Result<(), UseCaseError> {
        let after = change.after.record();
        let mut tx = self.door.open(actor).await?;
        let writer = Writer::of(actor, change.before.record());
        lock_in_agency(&mut tx, &writer, after.id).await?;
        let sql = format!(
            "UPDATE properties.properties SET version = $4, status = $5, updated_at = now(), \
             deleted_at = CASE WHEN $6 THEN now() END, \
             removed_by_member_id = CASE WHEN $6 THEN $7::uuid END, ({}) = ROW ({}) \
             WHERE workspace_id = $1 AND id = $2 AND version = $3 \
             AND (deleted_at IS NOT NULL) = $8 AND leaving_since IS NULL",
            DATA_COLUMNS.join(", "),
            placeholders(9)
        );
        let query = sqlx::query(AssertSqlSafe(sql))
            .bind(after.workspace_id)
            .bind(after.id)
            .bind(change.before.record().version)
            .bind(after.version)
            .bind(after.status.as_str())
            .bind(change.kind == HistoryKind::Removed)
            .bind(change.member_id)
            .bind(change.kind == HistoryKind::Restored);
        let written = bind_data!(query, after.data).execute(&mut *tx).await?;
        if written.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("property".into()));
        }
        let fits_a_rental = change.kind != HistoryKind::Removed
            && matches!(after.status, Status::Rented | Status::Sold)
            && after.data.purpose.has_rent();
        if !fits_a_rental && has_rental_in_force(&mut tx, after.workspace_id, after.id).await? {
            return Err(UseCaseError::Refused(RENTAL_IN_FORCE.into()));
        }
        // It was recorded since the use case looked.
        if change.kind == HistoryKind::Removed
            && ownership::has_pending_money(&mut tx, after.workspace_id, after.id).await?
        {
            return Err(UseCaseError::Refused(NOT_REMOVED_NOW.into()));
        }
        if change.kind == HistoryKind::Removed {
            let member_id = Some(change.member_id);
            cancel_open(&mut tx, after.workspace_id, &[after.id], member_id).await?;
            site_listing_copy::remove(&mut tx, after.workspace_id, after.id).await?;
        }
        site_listing_copy::refresh(&mut tx, after.workspace_id, after.id).await?;
        let (before, after) = (&change.before, &change.after);
        catalogue_epoch::raise_moved(&mut tx, before, after).await?;
        record_event(&mut tx, change.kind, before, after, change.member_id).await?;
        let prices = before.data().price_changes(after.data());
        let sections = before.data().changed_sections(after.data());
        let mut told: Vec<Told> = sections.into_iter().map(Told::of).collect();
        if !prices.is_empty() {
            told.push(Told::Price);
        }
        if before.record().status != after.record().status {
            told.push(Told::Status);
        }
        record_prices(&mut tx, prices, after.record(), change.member_id).await?;
        tell_captor(&mut tx, &writer, after.record().id, &told).await?;
        outbox::publish(&mut tx, &change.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn change_captor(
        &self,
        actor: &Actor,
        captor_member_id: Uuid,
        change: PropertyChange,
    ) -> Result<(), UseCaseError> {
        let (before, after) = (change.before.record(), change.after.record());
        let (mut tx, receiver) = self.door.open_to(actor, Some(captor_member_id)).await?;
        if !receiver.is_some_and(|receiver| Scope::from(&receiver).captor_id().is_some()) {
            return Err(UseCaseError::validation(
                "member_id",
                "Escolha um corretor, um administrador ou o titular desta conta.",
            ));
        }
        lock_property(&mut tx, &Writer::of(actor, before), after.id).await?;
        touch(&mut tx, before.version, after).await?;
        sqlx::query(
            "UPDATE properties.properties SET captor_member_id = $3 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(after.workspace_id)
        .bind(after.id)
        .bind(captor_member_id)
        .execute(&mut *tx)
        .await?;
        let (kind, sections) = (HistoryKind::Updated, [Section::Captor]);
        let member_id = Some(change.member_id);
        cancel_open(&mut tx, after.workspace_id, &[after.id], member_id).await?;
        insert_event(&mut tx, kind, None, &sections, after, member_id).await?;
        outbox::publish(&mut tx, &change.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list(
        &self,
        seen: SeenBy,
        filter: &PropertyFilter,
        page: PageRequest,
    ) -> Result<(Vec<StoredProperty>, u64), UseCaseError> {
        let filtered = filtered();
        let sql = format!("SELECT count(*) {filtered}");
        let query = sqlx::query_scalar(AssertSqlSafe(sql));
        let total: i64 = bind_filter!(query, seen, filter)
            .fetch_one(&self.pool)
            .await?;
        let sql = format!(
            "SELECT {} {filtered} {} LIMIT $25 OFFSET $26",
            columns(),
            order(filter.sort)
        );
        let query = sqlx::query_as(AssertSqlSafe(sql));
        let rows: Vec<PropertyRow> = bind_filter!(query, seen, filter)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let properties = rows.into_iter().map(TryInto::try_into);
        Ok((properties.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }

    async fn count_by(
        &self,
        seen: SeenBy,
        filter: &PropertyFilter,
        group: PropertyGroup,
    ) -> Result<HashMap<String, u64>, UseCaseError> {
        let key = match group {
            PropertyGroup::Status => "p.status",
            PropertyGroup::Purpose => "p.purpose",
            PropertyGroup::Category => "p.category",
        };
        let sql = format!("SELECT {key}, count(*) {} GROUP BY 1", filtered());
        let query = sqlx::query_as(AssertSqlSafe(sql));
        let rows: Vec<(String, i64)> = bind_filter!(query, seen, filter)
            .fetch_all(&self.pool)
            .await?;
        let counts = rows.into_iter();
        Ok(counts
            .map(|(key, count)| (key, count.unsigned_abs()))
            .collect())
    }

    async fn list_removed(
        &self,
        seen: SeenBy,
        page: PageRequest,
    ) -> Result<(Vec<RemovedProperty>, u64), UseCaseError> {
        let removed = format!(
            "FROM properties.properties p WHERE p.workspace_id = $1 \
             AND p.deleted_at IS NOT NULL AND p.anonymized_at IS NULL AND {}",
            seen_by("p", 2)
        );
        let total = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {removed}")))
            .bind(seen.workspace_id);
        let total: i64 = bind_seen!(total, seen).fetch_one(&self.pool).await?;
        let rows = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT id, code_number, title, city, district, deleted_at, removed_by_member_id \
             {removed} ORDER BY deleted_at DESC, id DESC LIMIT $4 OFFSET $5"
        )))
        .bind(seen.workspace_id);
        let rows: Vec<(Uuid, i32, String, String, String, OffsetDateTime, Uuid)> =
            bind_seen!(rows, seen)
                .bind(page.limit())
                .bind(page.offset())
                .fetch_all(&self.pool)
                .await?;
        let removed = rows.into_iter().map(
            |(id, code_number, title, city, district, removed_at, removed_by_member_id)| {
                RemovedProperty {
                    id,
                    code: property_code(code_number),
                    title,
                    city,
                    district,
                    removed_at,
                    removed_by_member_id,
                }
            },
        );
        Ok((removed.collect(), total.unsigned_abs()))
    }

    async fn list_repeated(
        &self,
        seen: SeenBy,
        ids: &[Uuid],
    ) -> Result<Vec<(Uuid, AddressMatch)>, UseCaseError> {
        let sql = format!(
            "SELECT p.id, other.* FROM properties.properties p CROSS JOIN LATERAL \
             (SELECT o.id, o.code_number, o.title, o.district {} \
             ORDER BY o.updated_at DESC, o.id DESC LIMIT $3) other \
             WHERE p.workspace_id = $1 AND p.id = ANY ($2) AND p.deleted_at IS NULL AND {}",
            repeated(4),
            seen_by("p", 4)
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(ids)
            .bind(MATCH_LIMIT);
        let rows: Vec<(Uuid, Uuid, i32, String, String)> =
            bind_seen!(rows, seen).fetch_all(&self.pool).await?;
        let repeated = rows
            .into_iter()
            .map(|(of, id, code_number, title, district)| {
                let code = property_code(code_number);
                let found = AddressMatch {
                    id,
                    code,
                    title,
                    district,
                };
                (of, found)
            });
        Ok(repeated.collect())
    }

    async fn list_captured(&self, seen: SeenBy) -> Result<Vec<CapturedProperty>, UseCaseError> {
        let captured = format!(
            "SELECT p.id, p.code_number, p.title FROM properties.properties p \
             WHERE p.workspace_id = $1 AND p.deleted_at IS NULL AND {}",
            seen_by("p", 2)
        );
        let captured = sqlx::query_as(AssertSqlSafe(captured)).bind(seen.workspace_id);
        let captured: Vec<(Uuid, i32, String)> =
            bind_seen!(captured, seen).fetch_all(&self.pool).await?;
        let property = |(id, code_number, title)| CapturedProperty {
            id,
            code: property_code(code_number),
            title,
        };
        Ok(captured.into_iter().map(property).collect())
    }

    async fn list_captors(&self, seen: SeenBy) -> Result<Vec<Uuid>, UseCaseError> {
        let captors = format!(
            "SELECT DISTINCT p.captor_member_id FROM properties.properties p \
             WHERE p.workspace_id = $1 AND p.deleted_at IS NULL \
             AND p.captor_member_id IS NOT NULL AND {}",
            seen_by("p", 2)
        );
        let captors = sqlx::query_scalar(AssertSqlSafe(captors)).bind(seen.workspace_id);
        Ok(bind_seen!(captors, seen).fetch_all(&self.pool).await?)
    }

    async fn new_arrivals(
        &self,
        workspace_id: Uuid,
        ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, UseCaseError> {
        let new: Vec<Uuid> = sqlx::query_scalar(
            "SELECT property_id FROM properties.arrivals \
             WHERE workspace_id = $1 AND property_id = ANY ($2) AND reviewed_at IS NULL",
        )
        .bind(workspace_id)
        .bind(ids)
        .fetch_all(&self.pool)
        .await?;
        Ok(new.into_iter().collect())
    }

    async fn find_arrival(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ArrivalToReview>, UseCaseError> {
        type Row = (
            OffsetDateTime,
            Option<OffsetDateTime>,
            Option<String>,
            Vec<String>,
            bool,
        );
        let row: Option<Row> = sqlx::query_as(
            "SELECT arrived_at, reviewed_at, authorization_state, missing_files, \
             has_rental_without_party FROM properties.arrivals WHERE workspace_id = $1 AND property_id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        let Some((arrived_at, reviewed_at, state, missing_files, has_rental_without_party)) = row
        else {
            return Ok(None);
        };
        let authorization = state.map(|state| {
            stored(
                "arrivals.authorization_state",
                ArrivedAuthorization::parse(&state),
            )
        });
        Ok(Some(ArrivalToReview {
            arrived_at,
            reviewed_at,
            authorization: authorization.transpose()?,
            missing_files,
            has_rental_without_party,
        }))
    }

    async fn review_arrival(
        &self,
        actor: &Actor,
        id: Uuid,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.door.open(actor).await?;
        let was_reviewed: Option<bool> = sqlx::query_scalar(
            "SELECT reviewed_at IS NOT NULL FROM properties.arrivals \
             WHERE workspace_id = $1 AND property_id = $2 FOR UPDATE",
        )
        .bind(actor.workspace_id())
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if was_reviewed.ok_or(UseCaseError::NotFound("property"))? {
            return Ok(());
        }
        sqlx::query("UPDATE properties.arrivals SET reviewed_at = now() WHERE workspace_id = $1 AND property_id = $2")
            .bind(actor.workspace_id())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_places(&self, seen: SeenBy) -> Result<Vec<StatePlaces>, UseCaseError> {
        let rows = places_sql("properties.properties p", &seen_by("p", 2));
        let rows = sqlx::query_as(AssertSqlSafe(rows)).bind(seen.workspace_id);
        Ok(places(bind_seen!(rows, seen).fetch_all(&self.pool).await?))
    }

    async fn list_matches(
        &self,
        seen: SeenBy,
        address: &PropertyAddress,
        except_id: Option<Uuid>,
    ) -> Result<Vec<AddressMatch>, UseCaseError> {
        let sql = format!(
            "SELECT id, code_number, title, district FROM properties.properties p \
             WHERE workspace_id = $1 AND deleted_at IS NULL AND zip_code = $2 \
             AND id IS DISTINCT FROM $3 AND {} AND {} \
             ORDER BY updated_at DESC, id DESC LIMIT $9",
            same_address(["$4", "$5::text", "$6::text", "$7::text", "$8::text"]),
            seen_by("p", 10)
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(seen.workspace_id)
            .bind(&address.zip_code)
            .bind(except_id)
            .bind(&address.number)
            .bind(&address.complement)
            .bind(&address.street)
            .bind(&address.block)
            .bind(&address.unit)
            .bind(MATCH_LIMIT);
        let rows: Vec<(Uuid, i32, String, String)> =
            bind_seen!(rows, seen).fetch_all(&self.pool).await?;
        let matches = rows
            .into_iter()
            .map(|(id, code_number, title, district)| AddressMatch {
                id,
                code: property_code(code_number),
                title,
                district,
            });
        Ok(matches.collect())
    }

    async fn list_price_changes(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PricedLine>, u64), UseCaseError> {
        let (rows, total) = self
            .history_rows(workspace_id, id, "WHERE price_kind IS NOT NULL", page)
            .await?;
        let lines = rows.iter().map(|row| {
            Ok(PricedLine {
                price: row.price()?,
                changed_by_member_id: row.changed_by_member_id,
                changed_at: row.changed_at,
            })
        });
        Ok((lines.collect::<Result<_, UseCaseError>>()?, total))
    }

    async fn list_history(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<HistoryLine>, u64), UseCaseError> {
        let (rows, total) = self.history_rows(workspace_id, id, "", page).await?;
        let lines = rows.into_iter().map(|row| {
            let reason = row.referral_reason.clone().zip(row.referrer_ids.clone());
            Ok(HistoryLine {
                event: row.event()?,
                changed_by_member_id: row.changed_by_member_id,
                changed_at: row.changed_at,
                reason: reason.map(|(text, referrer_ids)| ReferralReason { text, referrer_ids }),
            })
        });
        Ok((lines.collect::<Result<_, UseCaseError>>()?, total))
    }
}

impl PostgresPropertyRepository {
    async fn history_rows(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        only: &'static str,
        page: PageRequest,
    ) -> Result<(Vec<HistoryRow>, u64), UseCaseError> {
        let sql = format!("SELECT count(*) FROM ({HISTORY}) AS line {only}");
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        let sql = format!(
            "SELECT * FROM ({HISTORY}) AS line {only} \
             ORDER BY changed_at DESC, id DESC LIMIT $3 OFFSET $4"
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        Ok((rows, total.unsigned_abs()))
    }
}

#[cfg(test)]
mod tests;
