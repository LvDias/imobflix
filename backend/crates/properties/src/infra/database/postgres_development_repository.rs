use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::postgres_property_repository::{places, places_sql};
use super::postgres_unit_repository::close_reservations;
use super::property_row::stored;
use super::reserved_deals::ReservedDeals;
use crate::application::repositories::traits::{
    DevelopmentChange, DevelopmentEvent, DevelopmentFilter, DevelopmentRepository, DevelopmentSort,
    RemovedDevelopment, SameName, StatePlaces, StoredDevelopment,
};
use crate::enterprise::entities::{
    Developer, Development, DevelopmentData, DevelopmentRecord, PriceList, PricedPlan,
    current_and_next,
};
use crate::enterprise::value_objects::{Category, DevelopmentEventKind, DevelopmentSection, Works};

mod floor_plans;
mod price_lists;

pub use floor_plans::PostgresFloorPlanRepository;
pub use price_lists::PostgresPriceListRepository;

const DEVELOPER: &str = "v.id, v.workspace_id, v.version, v.name, (SELECT count(*) \
     FROM properties.developments n WHERE n.workspace_id = v.workspace_id \
     AND n.developer_id = v.id AND n.deleted_at IS NULL) AS developments_count";

pub struct PostgresDevelopmentRepository {
    pool: PgPool,
    deals: Arc<dyn ReservedDeals>,
}

impl PostgresDevelopmentRepository {
    pub fn new(pool: PgPool, deals: Arc<dyn ReservedDeals>) -> Self {
        Self { pool, deals }
    }

    /// The rows with their floor plans, prices and price lists.
    async fn complete(
        &self,
        workspace_id: Uuid,
        rows: Vec<DevelopmentRow>,
        today: Date,
    ) -> Result<Vec<StoredDevelopment>, UseCaseError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        let mut conn = self.pool.acquire().await?;
        let lists = read_price_lists(&mut conn, workspace_id, &ids, today).await?;
        let mut found = Vec::new();
        for row in rows {
            let own = lists.iter().filter(|(id, _)| *id == row.id);
            let (price_list, next) = current_and_next(own.map(|(_, list)| list.clone()), today);
            found.push(row.stored(price_list, next)?);
        }
        let current = found
            .iter()
            .filter_map(|one| one.price_list.as_ref())
            .map(|list| list.id);
        let current: Vec<Uuid> = current.collect();
        let plans = floor_plans::read(&mut conn, workspace_id, &ids, &current).await?;
        for one in &mut found {
            let id = one.development.record().id;
            let own = plans
                .iter()
                .filter(|plan: &&PricedPlan| plan.floor_plan.record().development_id == id);
            one.floor_plans = own.cloned().collect();
        }
        Ok(found)
    }
}

#[derive(sqlx::FromRow)]
struct DevelopmentRow {
    id: Uuid,
    workspace_id: Uuid,
    registered_by_member_id: Uuid,
    version: i64,
    catalog_version: i64,
    name: String,
    category: String,
    works: Option<String>,
    delivery_month: Option<Date>,
    registration_number: Option<String>,
    differentials: Vec<String>,
    state: String,
    city: String,
    district: String,
    zip_code: Option<String>,
    street: Option<String>,
    street_number: Option<String>,
    complement: Option<String>,
    reference_points: Vec<String>,
    description: Option<String>,
    private_notes: Option<String>,
    created_at: OffsetDateTime,
    updated_at: OffsetDateTime,
    price_lists_count: i64,
    photos_count: i64,
    developer_id: Uuid,
    developer_version: i64,
    developer_name: String,
    developments_count: i64,
}

const DEVELOPMENT: &str = "SELECT d.*, v.version AS developer_version, v.name AS developer_name, \
     (SELECT count(*) FROM properties.developments n WHERE n.workspace_id = v.workspace_id \
     AND n.developer_id = v.id AND n.deleted_at IS NULL) AS developments_count, \
     (SELECT count(*) FROM properties.price_lists l WHERE l.workspace_id = d.workspace_id \
     AND l.development_id = d.id) AS price_lists_count, \
     (SELECT count(*) FROM properties.photos ph WHERE ph.workspace_id = d.workspace_id \
     AND ph.development_id = d.id) AS photos_count \
     FROM properties.developments d JOIN properties.developers v \
     ON v.workspace_id = d.workspace_id AND v.id = d.developer_id WHERE d.workspace_id = $1";

impl DevelopmentRow {
    fn stored(
        self,
        price_list: Option<PriceList>,
        next_price_list: Option<PriceList>,
    ) -> Result<StoredDevelopment, UseCaseError> {
        Ok(StoredDevelopment {
            price_list,
            next_price_list,
            price_lists_count: self.price_lists_count,
            photos_count: self.photos_count,
            floor_plans: Vec::new(),
            created_at: self.created_at,
            updated_at: self.updated_at,
            developer: Developer {
                id: self.developer_id,
                workspace_id: self.workspace_id,
                version: self.developer_version,
                name: self.developer_name.clone(),
                developments_count: self.developments_count,
            },
            development: self.development()?,
        })
    }

    fn development(self) -> Result<Development, UseCaseError> {
        Ok(Development::restore(DevelopmentRecord {
            id: self.id,
            workspace_id: self.workspace_id,
            registered_by_member_id: self.registered_by_member_id,
            version: self.version,
            catalog_version: self.catalog_version,
            data: DevelopmentData {
                name: self.name,
                developer_name: self.developer_name,
                category: stored("developments.category", Category::parse(&self.category))?,
                works: self
                    .works
                    .map(|works| stored("developments.works", Works::parse(&works)))
                    .transpose()?,
                delivery_month: self.delivery_month,
                registration_number: self.registration_number,
                differentials: self.differentials,
                state: self.state,
                city: self.city,
                district: self.district,
                zip_code: self.zip_code,
                street: self.street,
                number: self.street_number,
                complement: self.complement,
                reference_points: self.reference_points,
                description: self.description,
                private_notes: self.private_notes,
            },
        }))
    }
}

/// Of the price list `l`: moving its first day to the future does not make it one that waits.
const STARTED_BEFORE_A_CORRECTION: &str = "EXISTS (SELECT 1 FROM properties.price_list_changes g \
     WHERE g.workspace_id = l.workspace_id AND g.price_list_id = l.id \
     AND g.from_starts_on <= (g.changed_at AT TIME ZONE 'America/Sao_Paulo')::date)";

/// The last one that started of each development and every one that waits.
async fn read_price_lists(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    development_ids: &[Uuid],
    today: Date,
) -> Result<Vec<(Uuid, PriceList)>, UseCaseError> {
    type Row = (Uuid, Uuid, Date, Option<Date>, Uuid, OffsetDateTime, bool);
    let sql = format!(
        "SELECT l.development_id, l.id, l.starts_on, l.ends_on, l.saved_by_member_id, l.created_at, \
         {STARTED_BEFORE_A_CORRECTION} \
         FROM properties.price_lists l WHERE l.workspace_id = $1 AND l.development_id = ANY ($2) \
         AND NOT EXISTS (SELECT 1 FROM properties.price_lists later \
         WHERE later.workspace_id = l.workspace_id AND later.development_id = l.development_id \
         AND later.starts_on > l.starts_on AND later.starts_on <= $3)"
    );
    let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
        .bind(workspace_id)
        .bind(development_ids)
        .bind(today)
        .fetch_all(conn)
        .await?;
    let lists = rows.into_iter().map(
        |(development_id, id, starts_on, ends_on, saved_by_member_id, saved_at, started)| {
            let list = PriceList {
                id,
                starts_on,
                ends_on,
                saved_by_member_id,
                saved_at,
                started_before_a_correction: started,
            };
            (development_id, list)
        },
    );
    Ok(lists.collect())
}

/// In the order of `bind_data!`.
const DATA_COLUMNS: &str = "name, category, works, delivery_month, registration_number, \
     differentials, state, city, district, zip_code, street, street_number, complement, \
     reference_points, description, private_notes";

macro_rules! bind_data {
    ($query:expr, $data:expr) => {
        $query
            .bind(&$data.name)
            .bind($data.category.as_str())
            .bind($data.works.map(Works::as_str))
            .bind($data.delivery_month)
            .bind(&$data.registration_number)
            .bind(&$data.differentials)
            .bind(&$data.state)
            .bind(&$data.city)
            .bind(&$data.district)
            .bind(&$data.zip_code)
            .bind(&$data.street)
            .bind(&$data.number)
            .bind(&$data.complement)
            .bind(&$data.reference_points)
            .bind(&$data.description)
            .bind(&$data.private_notes)
    };
}

/// One at a time in the account, before any development: choosing, renaming and erasing a
/// developer never wait for each other in two orders.
async fn hold_developers(conn: &mut PgConnection, workspace_id: Uuid) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('properties.developers:' || $1, 0))",
    )
    .bind(workspace_id.to_string())
    .execute(conn)
    .await?;
    Ok(())
}

/// The one of the account with this name, as it is written there, or a new one.
async fn choose_developer(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    name: &str,
) -> Result<Uuid, UseCaseError> {
    let id = sqlx::query_scalar(
        "INSERT INTO properties.developers AS known (id, workspace_id, name, created_at) \
         VALUES ($1, $2, $3, now()) ON CONFLICT (workspace_id, name_key) \
         DO UPDATE SET name = known.name RETURNING id",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(name)
    .fetch_one(conn)
    .await?;
    Ok(id)
}

struct Event<'a> {
    kind: DevelopmentEventKind,
    workspace_id: Uuid,
    development_id: Uuid,
    sections: &'a [DevelopmentSection],
    floor_plan_id: Option<Uuid>,
    price_list_id: Option<Uuid>,
    member_id: Uuid,
}

async fn record_event(conn: &mut PgConnection, event: Event<'_>) -> Result<(), UseCaseError> {
    let sections = event.sections.iter().map(|section| section.as_str());
    sqlx::query(
        "INSERT INTO properties.development_history (id, workspace_id, development_id, kind, \
         sections, floor_plan_id, price_list_id, changed_by_member_id, changed_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, now())",
    )
    .bind(Uuid::now_v7())
    .bind(event.workspace_id)
    .bind(event.development_id)
    .bind(event.kind.as_str())
    .bind(sections.collect::<Vec<_>>())
    .bind(event.floor_plan_id)
    .bind(event.price_list_id)
    .bind(event.member_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The last list that started, of the development `d`. `$10` is today.
const CURRENT_LIST: &str = "(SELECT l.id FROM properties.price_lists l \
     WHERE l.workspace_id = d.workspace_id AND l.development_id = d.id AND l.starts_on <= $10 \
     ORDER BY l.starts_on DESC LIMIT 1)";

/// Bedrooms and price are of the same floor plan, never of an unavailable one.
fn filtered() -> String {
    format!(
        "FROM properties.developments d JOIN properties.developers v \
         ON v.workspace_id = d.workspace_id AND v.id = d.developer_id \
         WHERE d.workspace_id = $1 AND d.deleted_at IS NULL \
         AND ($2::text IS NULL \
              OR strpos(properties.search_key(d.name), (SELECT properties.search_key($2))) > 0 \
              OR strpos(v.name_key, (SELECT properties.search_key($2))) > 0) \
         AND ($3::text IS NULL OR d.state = $3) \
         AND ($4::text IS NULL \
              OR properties.search_key(d.city) = (SELECT properties.search_key($4))) \
         AND ($5::text IS NULL \
              OR properties.search_key(d.district) = (SELECT properties.search_key($5))) \
         AND ($6::text IS NULL OR d.works = $6) \
         AND (num_nonnulls($7::smallint, $8::bigint, $9::bigint) = 0 OR EXISTS ( \
              SELECT 1 FROM properties.floor_plans f LEFT JOIN properties.price_list_prices r \
              ON r.workspace_id = f.workspace_id AND r.floor_plan_id = f.id \
              AND r.price_list_id = {CURRENT_LIST} \
              WHERE f.workspace_id = d.workspace_id AND f.development_id = d.id \
              AND f.deleted_at IS NULL AND f.availability <> 'unavailable' \
              AND ($7 IS NULL OR f.bedrooms >= $7) \
              AND ($8 IS NULL OR r.price_cents >= $8) \
              AND ($9 IS NULL OR r.price_cents <= $9)))"
    )
}

fn order(sort: DevelopmentSort) -> String {
    let key = match sort {
        DevelopmentSort::Updated => "d.updated_at DESC".to_string(),
        DevelopmentSort::DeliveryAsc => "d.delivery_month ASC NULLS LAST".to_string(),
        DevelopmentSort::PriceAsc => format!(
            "(SELECT min(r.price_cents) FROM properties.floor_plans f \
             JOIN properties.price_list_prices r \
             ON r.workspace_id = f.workspace_id AND r.floor_plan_id = f.id \
             WHERE r.price_list_id = {CURRENT_LIST} AND f.workspace_id = d.workspace_id \
             AND f.deleted_at IS NULL AND f.availability <> 'unavailable') ASC NULLS LAST"
        ),
    };
    format!("ORDER BY {key}, d.id DESC")
}

macro_rules! bind_filter {
    ($query:expr, $workspace_id:expr, $filter:expr, $today:expr) => {
        $query
            .bind($workspace_id)
            .bind(&$filter.text)
            .bind(&$filter.state)
            .bind(&$filter.city)
            .bind(&$filter.district)
            .bind($filter.works.map(Works::as_str))
            .bind($filter.bedrooms_from)
            .bind($filter.price_from)
            .bind($filter.price_to)
            .bind($today)
    };
}

type DeveloperRow = (Uuid, Uuid, i64, String, i64);

fn developer((id, workspace_id, version, name, developments_count): DeveloperRow) -> Developer {
    Developer {
        id,
        workspace_id,
        version,
        name,
        developments_count,
    }
}

#[async_trait]
impl DevelopmentRepository for PostgresDevelopmentRepository {
    async fn find_action(
        &self,
        workspace_id: Uuid,
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let found: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, registered_by_member_id FROM properties.developments \
             WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(workspace_id)
        .bind(action_id)
        .fetch_optional(&self.pool)
        .await?;
        match found {
            Some((_, author)) if author != member_id => Err(UseCaseError::NotFound("development")),
            found => Ok(found.map(|(id, _)| id)),
        }
    }

    async fn find_same_name(
        &self,
        development: &Development,
    ) -> Result<Option<SameName>, UseCaseError> {
        let record = development.record();
        let found: Option<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT d.id, d.name, v.name, d.district FROM properties.developments d \
             JOIN properties.developers v \
             ON v.workspace_id = d.workspace_id AND v.id = d.developer_id \
             WHERE d.workspace_id = $1 AND d.deleted_at IS NULL AND d.id <> $2 \
             AND properties.search_key(d.name) = properties.search_key($3) AND d.state = $4 \
             AND properties.search_key(d.city) = properties.search_key($5) \
             ORDER BY d.updated_at DESC, d.id DESC LIMIT 1",
        )
        .bind(record.workspace_id)
        .bind(record.id)
        .bind(&record.data.name)
        .bind(&record.data.state)
        .bind(&record.data.city)
        .fetch_optional(&self.pool)
        .await?;
        Ok(found.map(|(id, name, developer_name, district)| SameName {
            id,
            name,
            developer_name,
            district,
        }))
    }

    async fn find_developer_name(
        &self,
        workspace_id: Uuid,
        name: &str,
    ) -> Result<Option<String>, UseCaseError> {
        let known = sqlx::query_scalar(
            "SELECT name FROM properties.developers \
             WHERE workspace_id = $1 AND name_key = properties.search_key($2)",
        )
        .bind(workspace_id)
        .bind(name)
        .fetch_optional(&self.pool)
        .await?;
        Ok(known)
    }

    async fn register(
        &self,
        development: &Development,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let record = development.record();
        let mut tx = self.pool.begin().await?;
        hold_developers(&mut tx, record.workspace_id).await?;
        let name = &record.data.developer_name;
        let developer_id = choose_developer(&mut tx, record.workspace_id, name).await?;
        let sql = format!(
            "INSERT INTO properties.developments (id, workspace_id, action_id, developer_id, \
             registered_by_member_id, created_at, updated_at, {DATA_COLUMNS}) \
             VALUES ($1, $2, $3, $4, $5, now(), now(), $6, $7, $8, $9, $10, $11, $12, $13, $14, \
             $15, $16, $17, $18, $19, $20, $21) \
             ON CONFLICT (workspace_id, action_id) DO NOTHING"
        );
        let query = sqlx::query(AssertSqlSafe(sql))
            .bind(record.id)
            .bind(record.workspace_id)
            .bind(action_id)
            .bind(developer_id)
            .bind(record.registered_by_member_id);
        let inserted = bind_data!(query, record.data).execute(&mut *tx).await?;
        if inserted.rows_affected() == 0 {
            tx.rollback().await?;
            return self
                .find_action(
                    record.workspace_id,
                    record.registered_by_member_id,
                    action_id,
                )
                .await?
                .ok_or(UseCaseError::NotFound("development"));
        }
        let event = Event {
            kind: DevelopmentEventKind::Registered,
            workspace_id: record.workspace_id,
            development_id: record.id,
            sections: &[],
            floor_plan_id: None,
            price_list_id: None,
            member_id: record.registered_by_member_id,
        };
        record_event(&mut tx, event).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(record.id)
    }

    async fn find(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        today: Date,
    ) -> Result<Option<StoredDevelopment>, UseCaseError> {
        let sql = format!("{DEVELOPMENT} AND d.id = $2 AND d.deleted_at IS NULL");
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .fetch_all(&self.pool)
            .await?;
        Ok(self.complete(workspace_id, rows, today).await?.pop())
    }

    async fn find_removed(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Development>, UseCaseError> {
        let sql = format!("{DEVELOPMENT} AND d.id = $2 AND d.deleted_at IS NOT NULL");
        let row: Option<DevelopmentRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(DevelopmentRow::development).transpose()
    }

    async fn save(&self, change: DevelopmentChange) -> Result<(), UseCaseError> {
        let after = change.after.record();
        let before = change.before.record();
        let mut tx = self.pool.begin().await?;
        // A rename meanwhile is not another choice, so the name is only followed when it changed.
        let mut chosen: Option<(Uuid, Uuid)> = None;
        if after.data.developer_name != before.data.developer_name {
            hold_developers(&mut tx, after.workspace_id).await?;
            let previous: Uuid = sqlx::query_scalar(
                "SELECT developer_id FROM properties.developments \
                 WHERE workspace_id = $1 AND id = $2",
            )
            .bind(after.workspace_id)
            .bind(after.id)
            .fetch_one(&mut *tx)
            .await?;
            let name = &after.data.developer_name;
            let next = choose_developer(&mut tx, after.workspace_id, name).await?;
            chosen = Some((previous, next));
        }
        let sql = format!(
            "UPDATE properties.developments SET version = $4, updated_at = now(), \
             deleted_at = CASE WHEN $5 THEN now() END, \
             removed_by_member_id = CASE WHEN $5 THEN $6::uuid END, \
             developer_id = coalesce($8::uuid, developer_id), ({DATA_COLUMNS}) = \
             ROW ($9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22, $23, $24) \
             WHERE workspace_id = $1 AND id = $2 AND version = $3 \
             AND (deleted_at IS NOT NULL) = $7"
        );
        let query = sqlx::query(AssertSqlSafe(sql))
            .bind(after.workspace_id)
            .bind(after.id)
            .bind(before.version)
            .bind(after.version)
            .bind(change.kind == DevelopmentEventKind::Removed)
            .bind(change.member_id)
            .bind(change.kind == DevelopmentEventKind::Restored)
            .bind(chosen.map(|(_, next)| next));
        let written = bind_data!(query, after.data).execute(&mut *tx).await?;
        if written.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("development".into()));
        }
        if change.kind == DevelopmentEventKind::Removed {
            let ids = (after.workspace_id, after.id);
            close_reservations(&mut tx, self.deals.as_ref(), ids, change.member_id).await?;
        }
        if let Some((previous, _)) = chosen {
            sqlx::query(
                "DELETE FROM properties.developers v WHERE v.workspace_id = $1 AND v.id = $2 \
                 AND NOT EXISTS (SELECT 1 FROM properties.developments d \
                 WHERE d.workspace_id = v.workspace_id AND d.developer_id = v.id)",
            )
            .bind(after.workspace_id)
            .bind(previous)
            .execute(&mut *tx)
            .await?;
        }
        let event = Event {
            kind: change.kind,
            workspace_id: after.workspace_id,
            development_id: after.id,
            sections: &before.data.changed_sections(&after.data),
            floor_plan_id: None,
            price_list_id: None,
            member_id: change.member_id,
        };
        record_event(&mut tx, event).await?;
        outbox::publish(&mut tx, &change.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list(
        &self,
        workspace_id: Uuid,
        filter: &DevelopmentFilter,
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<StoredDevelopment>, u64), UseCaseError> {
        // `$10` is only in part of the text, and has to be in every one.
        let filtered = format!("{} AND $10::date IS NOT NULL", filtered());
        let sql = format!("SELECT count(*) {filtered}");
        let query = sqlx::query_scalar(AssertSqlSafe(sql));
        let total: i64 = bind_filter!(query, workspace_id, filter, today)
            .fetch_one(&self.pool)
            .await?;
        let sql = format!(
            "SELECT d.id {filtered} {} LIMIT $11 OFFSET $12",
            order(filter.sort)
        );
        let query = sqlx::query_scalar(AssertSqlSafe(sql));
        let ids: Vec<Uuid> = bind_filter!(query, workspace_id, filter, today)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let sql = format!(
            "{DEVELOPMENT} AND d.id = ANY ($2) AND d.deleted_at IS NULL \
             ORDER BY array_position($2, d.id)"
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(&ids)
            .fetch_all(&self.pool)
            .await?;
        let found = self.complete(workspace_id, rows, today).await?;
        Ok((found, total.unsigned_abs()))
    }

    async fn list_removed(
        &self,
        workspace_id: Uuid,
        only_registered_by: Option<Uuid>,
        page: PageRequest,
    ) -> Result<(Vec<RemovedDevelopment>, u64), UseCaseError> {
        const REMOVED: &str = "FROM properties.developments d JOIN properties.developers v \
             ON v.workspace_id = d.workspace_id AND v.id = d.developer_id \
             WHERE d.workspace_id = $1 AND d.deleted_at IS NOT NULL \
             AND ($2::uuid IS NULL OR d.registered_by_member_id = $2)";
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {REMOVED}")))
            .bind(workspace_id)
            .bind(only_registered_by)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<(Uuid, String, String, String, String, OffsetDateTime, Uuid)> =
            sqlx::query_as(AssertSqlSafe(format!(
                "SELECT d.id, d.name, v.name, d.city, d.district, d.deleted_at, \
                 d.removed_by_member_id {REMOVED} \
                 ORDER BY d.deleted_at DESC, d.id DESC LIMIT $3 OFFSET $4"
            )))
            .bind(workspace_id)
            .bind(only_registered_by)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let removed = rows.into_iter().map(
            |(id, name, developer_name, city, district, removed_at, removed_by_member_id)| {
                RemovedDevelopment {
                    id,
                    name,
                    developer_name,
                    city,
                    district,
                    removed_at,
                    removed_by_member_id,
                }
            },
        );
        Ok((removed.collect(), total.unsigned_abs()))
    }

    async fn list_places(&self, workspace_id: Uuid) -> Result<Vec<StatePlaces>, UseCaseError> {
        let rows = sqlx::query_as(AssertSqlSafe(places_sql("properties.developments", "TRUE")))
            .bind(workspace_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(places(rows))
    }

    async fn list_history(
        &self,
        workspace_id: Uuid,
        id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<DevelopmentEvent>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.development_history \
             WHERE workspace_id = $1 AND development_id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        type Row = (
            String,
            Vec<String>,
            Option<String>,
            Option<Date>,
            Uuid,
            OffsetDateTime,
        );
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT h.kind, h.sections, f.name, l.starts_on, h.changed_by_member_id, h.changed_at \
             FROM properties.development_history h \
             LEFT JOIN properties.floor_plans f \
             ON f.workspace_id = h.workspace_id AND f.id = h.floor_plan_id \
             LEFT JOIN properties.price_lists l \
             ON l.workspace_id = h.workspace_id AND l.id = h.price_list_id \
             WHERE h.workspace_id = $1 AND h.development_id = $2 \
             ORDER BY h.changed_at DESC, h.id DESC LIMIT $3 OFFSET $4",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let events = rows.into_iter().map(
            |(kind, sections, floor_plan_name, price_list_starts_on, author, changed_at)| {
                let kind = DevelopmentEventKind::parse(&kind);
                let sections = sections.iter().map(|section| {
                    let section = DevelopmentSection::parse(section);
                    stored("development_history.sections", section)
                });
                Ok(DevelopmentEvent {
                    kind: stored("development_history.kind", kind)?,
                    sections: sections.collect::<Result<_, UseCaseError>>()?,
                    floor_plan_name,
                    price_list_starts_on,
                    changed_by_member_id: author,
                    changed_at,
                })
            },
        );
        let events = events.collect::<Result<_, UseCaseError>>()?;
        Ok((events, total.unsigned_abs()))
    }

    async fn list_developers(
        &self,
        workspace_id: Uuid,
        text: Option<&str>,
        page: PageRequest,
    ) -> Result<(Vec<Developer>, u64), UseCaseError> {
        const USED: &str = "FROM properties.developers v WHERE v.workspace_id = $1 \
             AND ($2::text IS NULL \
                  OR strpos(v.name_key, (SELECT properties.search_key($2))) > 0) \
             AND EXISTS (SELECT 1 FROM properties.developments d \
             WHERE d.workspace_id = v.workspace_id AND d.developer_id = v.id \
             AND d.deleted_at IS NULL)";
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {USED}")))
            .bind(workspace_id)
            .bind(text)
            .fetch_one(&self.pool)
            .await?;
        let rows: Vec<DeveloperRow> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT {DEVELOPER} {USED} ORDER BY v.name_key LIMIT $3 OFFSET $4"
        )))
        .bind(workspace_id)
        .bind(text)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let developers = rows.into_iter().map(developer).collect();
        Ok((developers, total.unsigned_abs()))
    }

    async fn find_developer(
        &self,
        workspace_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Developer>, UseCaseError> {
        let sql = format!(
            "SELECT {DEVELOPER} FROM properties.developers v WHERE v.workspace_id = $1 AND v.id = $2"
        );
        let row: Option<DeveloperRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(developer))
    }

    async fn rename_developer(
        &self,
        renamed: &Developer,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        hold_developers(&mut tx, renamed.workspace_id).await?;
        let is_listed: Option<bool> = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.developments d \
             WHERE d.workspace_id = v.workspace_id AND d.developer_id = v.id \
             AND d.deleted_at IS NULL) FROM properties.developers v \
             WHERE v.workspace_id = $1 AND v.id <> $2 AND v.name_key = properties.search_key($3)",
        )
        .bind(renamed.workspace_id)
        .bind(renamed.id)
        .bind(&renamed.name)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some(is_listed) = is_listed {
            let message = match is_listed {
                true => "Já existe uma construtora com este nome. Escolha-a na lista.",
                false => "Já existe uma construtora com este nome, num empreendimento removido.",
            };
            return Err(UseCaseError::Refused(message.into()));
        }
        let written = sqlx::query(
            "UPDATE properties.developers SET name = $3, version = $4 \
             WHERE workspace_id = $1 AND id = $2 AND version = $4 - 1",
        )
        .bind(renamed.workspace_id)
        .bind(renamed.id)
        .bind(&renamed.name)
        .bind(renamed.version)
        .execute(&mut *tx)
        .await?;
        if written.rows_affected() == 0 {
            return Err(UseCaseError::Conflict("developer".into()));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
