use async_trait::async_trait;
use rust_decimal::Decimal;
use shared_kernel::{OutboxEvent, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::{Event, record_event, stored};
use crate::application::repositories::traits::{FloorPlanChange, FloorPlanRepository};
use crate::enterprise::entities::{
    Development, FloorPlan, FloorPlanData, FloorPlanRecord, MAX_FLOOR_PLANS, Photo, PlanPrice,
    PricedPlan,
};
use crate::enterprise::value_objects::{Availability, Category, DevelopmentEventKind};
use crate::infra::database::photo_row::{COLUMNS as PHOTO, PhotoRow};
use crate::infra::database::postgres_unit_repository::refuse_plan_with_units;

pub struct PostgresFloorPlanRepository {
    pool: PgPool,
}

impl PostgresFloorPlanRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn repeated(
        &self,
        ids: [Uuid; 2],
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let [workspace_id, development_id] = ids;
        let found: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, development_id, added_by_member_id FROM properties.floor_plans \
             WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(workspace_id)
        .bind(action_id)
        .fetch_optional(&self.pool)
        .await?;
        match found {
            Some((id, development, author))
                if (development, author) == (development_id, member_id) =>
            {
                Ok(Some(id))
            }
            Some(_) => Err(UseCaseError::NotFound("floor plan")),
            None => Ok(None),
        }
    }
}

#[derive(sqlx::FromRow)]
struct FloorPlanRow {
    id: Uuid,
    workspace_id: Uuid,
    development_id: Uuid,
    version: i64,
    checked_on: Date,
    name: String,
    category: String,
    private_area: Option<Decimal>,
    total_area: Option<Decimal>,
    bedrooms: Option<i16>,
    suites: Option<i16>,
    bathrooms: Option<i16>,
    parking_spaces: Option<i16>,
    rooms: Option<i16>,
    floors: Option<i16>,
    private_bathroom: Option<bool>,
    availability: String,
    price_cents: Option<i64>,
    down_payment_cents: Option<i64>,
    installment_cents: Option<i64>,
    photos_count: i64,
}

impl TryFrom<FloorPlanRow> for PricedPlan {
    type Error = UseCaseError;

    fn try_from(row: FloorPlanRow) -> Result<Self, UseCaseError> {
        let availability = Availability::parse(&row.availability);
        let price = row.price_cents.map(|price_cents| PlanPrice {
            price_cents,
            down_payment_cents: row.down_payment_cents,
            installment_cents: row.installment_cents,
        });
        let floor_plan = FloorPlan::restore(FloorPlanRecord {
            id: row.id,
            workspace_id: row.workspace_id,
            development_id: row.development_id,
            version: row.version,
            checked_on: row.checked_on,
            data: FloorPlanData {
                name: row.name,
                category: stored("floor_plans.category", Category::parse(&row.category))?,
                private_area: row.private_area,
                total_area: row.total_area,
                bedrooms: row.bedrooms,
                suites: row.suites,
                bathrooms: row.bathrooms,
                parking_spaces: row.parking_spaces,
                rooms: row.rooms,
                floors: row.floors,
                private_bathroom: row.private_bathroom,
                availability: stored("floor_plans.availability", availability)?,
            },
        });
        Ok(Self {
            floor_plan,
            price,
            photos_count: row.photos_count,
        })
    }
}

/// Of the developments, without the removed ones, each one with its price in one of `price_lists`.
pub(super) async fn read(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    development_ids: &[Uuid],
    price_lists: &[Uuid],
) -> Result<Vec<PricedPlan>, UseCaseError> {
    let rows: Vec<FloorPlanRow> = sqlx::query_as(
        "SELECT f.*, r.price_cents, r.down_payment_cents, r.installment_cents, \
         (SELECT count(*) FROM properties.photos ph WHERE ph.workspace_id = f.workspace_id \
          AND ph.floor_plan_id = f.id) AS photos_count \
         FROM properties.floor_plans f LEFT JOIN properties.price_list_prices r \
         ON r.workspace_id = f.workspace_id AND r.floor_plan_id = f.id \
         AND r.price_list_id = ANY ($3) \
         WHERE f.workspace_id = $1 AND f.development_id = ANY ($2) AND f.deleted_at IS NULL \
         ORDER BY f.bedrooms NULLS LAST, coalesce(f.private_area, f.total_area) NULLS LAST, \
         f.name_key",
    )
    .bind(workspace_id)
    .bind(development_ids)
    .bind(price_lists)
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(TryInto::try_into).collect()
}

/// Holds the development before anything of it is written. False when it was removed.
async fn hold_development(
    conn: &mut PgConnection,
    record: &FloorPlanRecord,
    is_changed: bool,
    changes_catalog: bool,
) -> Result<bool, UseCaseError> {
    let written = sqlx::query(
        "UPDATE properties.developments SET \
         updated_at = CASE WHEN $4 THEN now() ELSE updated_at END, \
         catalog_version = catalog_version + CASE WHEN $3 THEN 1 ELSE 0 END \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
    )
    .bind(record.workspace_id)
    .bind(record.development_id)
    .bind(changes_catalog)
    .bind(is_changed)
    .execute(conn)
    .await?;
    Ok(written.rows_affected() > 0)
}

async fn check_name(conn: &mut PgConnection, record: &FloorPlanRecord) -> Result<(), UseCaseError> {
    let is_taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.floor_plans WHERE workspace_id = $1 \
         AND development_id = $2 AND id <> $3 AND deleted_at IS NULL \
         AND name_key = properties.search_key($4))",
    )
    .bind(record.workspace_id)
    .bind(record.development_id)
    .bind(record.id)
    .bind(&record.data.name)
    .fetch_one(conn)
    .await?;
    match is_taken {
        true => Err(UseCaseError::validation(
            "name",
            "Já existe uma planta com este nome.",
        )),
        false => Ok(()),
    }
}

/// In the order of `bind_data!`.
const DATA_COLUMNS: &str = "checked_on, name, category, private_area, total_area, bedrooms, \
     suites, bathrooms, parking_spaces, rooms, floors, private_bathroom, availability";

macro_rules! bind_data {
    ($query:expr, $record:expr) => {{
        let data = &$record.data;
        $query
            .bind($record.checked_on)
            .bind(&data.name)
            .bind(data.category.as_str())
            .bind(data.private_area)
            .bind(data.total_area)
            .bind(data.bedrooms)
            .bind(data.suites)
            .bind(data.bathrooms)
            .bind(data.parking_spaces)
            .bind(data.rooms)
            .bind(data.floors)
            .bind(data.private_bathroom)
            .bind(data.availability.as_str())
    }};
}

async fn erase_photos(
    conn: &mut PgConnection,
    record: &FloorPlanRecord,
) -> Result<Vec<Photo>, UseCaseError> {
    let rows: Vec<PhotoRow> = sqlx::query_as(AssertSqlSafe(format!(
        "DELETE FROM properties.photos ph WHERE ph.workspace_id = $1 AND ph.floor_plan_id = $2 \
         RETURNING {PHOTO}"
    )))
    .bind(record.workspace_id)
    .bind(record.id)
    .fetch_all(conn)
    .await?;
    rows.into_iter().map(TryInto::try_into).collect()
}

fn event(kind: DevelopmentEventKind, record: &FloorPlanRecord, member_id: Uuid) -> Event<'static> {
    Event {
        kind,
        workspace_id: record.workspace_id,
        development_id: record.development_id,
        sections: &[],
        floor_plan_id: Some(record.id),
        price_list_id: None,
        member_id,
    }
}

#[async_trait]
impl FloorPlanRepository for PostgresFloorPlanRepository {
    async fn find_action(
        &self,
        development: &Development,
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let record = development.record();
        let ids = [record.workspace_id, record.id];
        self.repeated(ids, member_id, action_id).await
    }

    async fn add(
        &self,
        floor_plan: &FloorPlan,
        member_id: Uuid,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let record = floor_plan.record();
        let mut tx = self.pool.begin().await?;
        if !hold_development(&mut tx, record, true, true).await? {
            return Err(UseCaseError::Refused(
                "Este empreendimento foi removido.".into(),
            ));
        }
        // The same send, saved while this one waited for the development.
        let ids = [record.workspace_id, record.development_id];
        let is_repeated: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.floor_plans \
             WHERE workspace_id = $1 AND action_id = $2)",
        )
        .bind(record.workspace_id)
        .bind(action_id)
        .fetch_one(&mut *tx)
        .await?;
        if is_repeated {
            tx.rollback().await?;
            let earlier = self.repeated(ids, member_id, action_id).await?;
            return earlier.ok_or(UseCaseError::NotFound("floor plan"));
        }
        let count: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.floor_plans WHERE workspace_id = $1 \
             AND development_id = $2 AND deleted_at IS NULL",
        )
        .bind(record.workspace_id)
        .bind(record.development_id)
        .fetch_one(&mut *tx)
        .await?;
        if count >= MAX_FLOOR_PLANS {
            return Err(UseCaseError::Refused(format!(
                "O empreendimento já tem {MAX_FLOOR_PLANS} plantas."
            )));
        }
        check_name(&mut tx, record).await?;
        let sql = format!(
            "INSERT INTO properties.floor_plans (id, workspace_id, development_id, action_id, \
             added_by_member_id, created_at, {DATA_COLUMNS}) \
             VALUES ($1, $2, $3, $4, $5, now(), $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
             $16, $17, $18) ON CONFLICT (workspace_id, action_id) DO NOTHING"
        );
        let query = sqlx::query(AssertSqlSafe(sql))
            .bind(record.id)
            .bind(record.workspace_id)
            .bind(record.development_id)
            .bind(action_id)
            .bind(member_id);
        let inserted = bind_data!(query, record).execute(&mut *tx).await?;
        // The same key, at the same instant, in another development.
        if inserted.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("floor plan"));
        }
        let kind = DevelopmentEventKind::FloorPlanAdded;
        record_event(&mut tx, event(kind, record, member_id)).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(record.id)
    }

    async fn save(&self, change: FloorPlanChange) -> Result<Vec<Photo>, UseCaseError> {
        let after = change.after.record();
        let changed = change.before.data().changed_fields(&after.data);
        let is_removed = change.kind == DevelopmentEventKind::FloorPlanRemoved;
        // Who is typing a price list does not lose it because somebody checked the availability.
        let changes_catalog = is_removed || changed.iter().any(|field| *field != "availability");
        let is_changed = is_removed || !changed.is_empty();
        let mut tx = self.pool.begin().await?;
        if !hold_development(&mut tx, after, is_changed, changes_catalog).await? {
            return Err(UseCaseError::Conflict("floor plan".into()));
        }
        // An old page is told so before anything of what it sent.
        let is_current: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.floor_plans WHERE workspace_id = $1 \
             AND development_id = $2 AND id = $3 AND version = $4 AND deleted_at IS NULL)",
        )
        .bind(after.workspace_id)
        .bind(after.development_id)
        .bind(after.id)
        .bind(change.before.record().version)
        .fetch_one(&mut *tx)
        .await?;
        if !is_current {
            return Err(UseCaseError::Conflict("floor plan".into()));
        }
        match is_removed {
            true => refuse_plan_with_units(&mut tx, after.workspace_id, after.id).await?,
            false => check_name(&mut tx, after).await?,
        }
        let sql = format!(
            "UPDATE properties.floor_plans SET version = $5, \
             deleted_at = CASE WHEN $6 THEN now() END, ({DATA_COLUMNS}) = \
             ROW ($7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19) \
             WHERE workspace_id = $1 AND development_id = $2 AND id = $3 AND version = $4"
        );
        let query = sqlx::query(AssertSqlSafe(sql))
            .bind(after.workspace_id)
            .bind(after.development_id)
            .bind(after.id)
            .bind(change.before.record().version)
            .bind(after.version)
            .bind(is_removed);
        bind_data!(query, after).execute(&mut *tx).await?;
        let photos = match is_removed {
            true => erase_photos(&mut tx, after).await?,
            false => Vec::new(),
        };
        if is_changed {
            record_event(&mut tx, event(change.kind, after, change.member_id)).await?;
        }
        outbox::publish(&mut tx, &change.audit).await?;
        tx.commit().await?;
        Ok(photos)
    }
}
