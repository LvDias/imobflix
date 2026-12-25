use async_trait::async_trait;
use shared_kernel::{PageRequest, UseCaseError, clock, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Transaction};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::{Event, STARTED_BEFORE_A_CORRECTION, record_event};
use crate::application::repositories::traits::{
    ListedPrice, PriceListChange, PriceListNotice, PriceListRepository, PriceListWrite,
    StoredPriceList,
};
use crate::enterprise::entities::{
    Corrections, PlanPrice, PriceList, PriceListContent, PriceListDays, PriceListState,
    first_day_taken, without_price,
};
use crate::enterprise::value_objects::DevelopmentEventKind;

pub struct PostgresPriceListRepository {
    pool: PgPool,
}

/// `$1` is the account, `$2` the development and `$3` today.
fn list_sql() -> String {
    format!(
        "SELECT l.id, l.starts_on, l.ends_on, l.saved_by_member_id, l.created_at, \
         {STARTED_BEFORE_A_CORRECTION} AS started_before_a_correction, \
         (SELECT c.id FROM properties.price_lists c WHERE c.workspace_id = $1 \
          AND c.development_id = $2 AND c.starts_on <= $3 \
          ORDER BY c.starts_on DESC LIMIT 1) AS current_id \
         FROM properties.price_lists l WHERE l.workspace_id = $1 AND l.development_id = $2"
    )
}

#[derive(sqlx::FromRow)]
struct ListRow {
    id: Uuid,
    starts_on: Date,
    ends_on: Option<Date>,
    saved_by_member_id: Uuid,
    created_at: OffsetDateTime,
    started_before_a_correction: bool,
    current_id: Option<Uuid>,
}

impl ListRow {
    fn shown(self, today: Date) -> (PriceList, PriceListState) {
        let list = PriceList {
            id: self.id,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            saved_by_member_id: self.saved_by_member_id,
            saved_at: self.created_at,
            started_before_a_correction: self.started_before_a_correction,
        };
        let state = list.state(self.current_id, today);
        (list, state)
    }
}

type PriceColumns = (Option<i64>, Option<i64>, Option<i64>);

fn price((price_cents, down_payment_cents, installment_cents): PriceColumns) -> Option<PlanPrice> {
    Some(PlanPrice {
        price_cents: price_cents?,
        down_payment_cents,
        installment_cents,
    })
}

#[derive(sqlx::FromRow)]
struct ChangeRow {
    name: Option<String>,
    from_price_cents: Option<i64>,
    from_down_payment_cents: Option<i64>,
    from_installment_cents: Option<i64>,
    to_price_cents: Option<i64>,
    to_down_payment_cents: Option<i64>,
    to_installment_cents: Option<i64>,
    from_starts_on: Option<Date>,
    from_ends_on: Option<Date>,
    to_starts_on: Option<Date>,
    to_ends_on: Option<Date>,
    changed_by_member_id: Uuid,
    changed_at: OffsetDateTime,
}

impl From<ChangeRow> for PriceListChange {
    fn from(row: ChangeRow) -> Self {
        let days = |starts_on: Option<Date>, ends_on| {
            starts_on.map(|starts_on| PriceListDays { starts_on, ends_on })
        };
        let from_days = days(row.from_starts_on, row.from_ends_on);
        Self {
            floor_plan_name: row.name,
            from: price((
                row.from_price_cents,
                row.from_down_payment_cents,
                row.from_installment_cents,
            )),
            to: price((
                row.to_price_cents,
                row.to_down_payment_cents,
                row.to_installment_cents,
            )),
            days: from_days.zip(days(row.to_starts_on, row.to_ends_on)),
            changed_by_member_id: row.changed_by_member_id,
            changed_at: row.changed_at,
        }
    }
}

/// Holds the development before anything of it is written, and gives its version.
async fn hold(conn: &mut PgConnection, write: &PriceListWrite) -> Result<i64, UseCaseError> {
    let version: Option<i64> = sqlx::query_scalar(
        "SELECT catalog_version FROM properties.developments \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL FOR NO KEY UPDATE",
    )
    .bind(write.workspace_id)
    .bind(write.development_id)
    .fetch_optional(conn)
    .await?;
    version.ok_or_else(|| UseCaseError::Refused("Este empreendimento foi removido.".into()))
}

fn check_version(write: &PriceListWrite, version: i64) -> Result<(), UseCaseError> {
    match write.catalog_version == version {
        true => Ok(()),
        false => Err(UseCaseError::Conflict("price list".into())),
    }
}

/// What needs the other rows of the development.
async fn check_content(
    conn: &mut PgConnection,
    write: &PriceListWrite,
    content: &PriceListContent,
) -> Result<(), UseCaseError> {
    let plans: Vec<Uuid> = content.prices.iter().map(|(id, _)| *id).collect();
    let known: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM properties.floor_plans WHERE workspace_id = $1 \
         AND development_id = $2 AND deleted_at IS NULL AND id = ANY ($3)",
    )
    .bind(write.workspace_id)
    .bind(write.development_id)
    .bind(&plans)
    .fetch_one(&mut *conn)
    .await?;
    if known != plans.len() as i64 {
        let message = "Uma das plantas não é deste empreendimento ou foi removida.";
        return Err(UseCaseError::validation("prices", message));
    }
    let starts_on = content.days.starts_on;
    let is_taken: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.price_lists WHERE workspace_id = $1 \
         AND development_id = $2 AND id <> $3 AND starts_on = $4)",
    )
    .bind(write.workspace_id)
    .bind(write.development_id)
    .bind(write.price_list_id)
    .bind(starts_on)
    .fetch_one(conn)
    .await?;
    match is_taken {
        true => Err(first_day_taken(starts_on)),
        false => Ok(()),
    }
}

async fn insert_prices(
    conn: &mut PgConnection,
    write: &PriceListWrite,
    content: &PriceListContent,
) -> Result<(), UseCaseError> {
    let prices = &content.prices;
    let of = |read: fn(&PlanPrice) -> Option<i64>| -> Vec<Option<i64>> {
        prices.iter().map(|(_, price)| read(price)).collect()
    };
    sqlx::query(
        "INSERT INTO properties.price_list_prices (workspace_id, development_id, price_list_id, \
         floor_plan_id, price_cents, down_payment_cents, installment_cents) \
         SELECT $1, $2, $3, p.id, p.price, p.down, p.installment \
         FROM unnest($4::uuid[], $5::bigint[], $6::bigint[], $7::bigint[]) \
         AS p (id, price, down, installment)",
    )
    .bind(write.workspace_id)
    .bind(write.development_id)
    .bind(write.price_list_id)
    .bind(prices.iter().map(|(id, _)| *id).collect::<Vec<Uuid>>())
    .bind(of(|price| Some(price.price_cents)))
    .bind(of(|price| price.down_payment_cents))
    .bind(of(|price| price.installment_cents))
    .execute(conn)
    .await?;
    Ok(())
}

async fn insert_changes(
    conn: &mut PgConnection,
    write: &PriceListWrite,
    corrections: &Corrections,
) -> Result<(), UseCaseError> {
    if let Some((from, to)) = corrections.days {
        sqlx::query(
            "INSERT INTO properties.price_list_changes (id, workspace_id, development_id, \
             price_list_id, from_starts_on, from_ends_on, to_starts_on, to_ends_on, \
             changed_by_member_id, changed_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now())",
        )
        .bind(Uuid::now_v7())
        .bind(write.workspace_id)
        .bind(write.development_id)
        .bind(write.price_list_id)
        .bind(from.starts_on)
        .bind(from.ends_on)
        .bind(to.starts_on)
        .bind(to.ends_on)
        .bind(write.member_id)
        .execute(&mut *conn)
        .await?;
    }
    let prices = &corrections.prices;
    let from = |read: fn(PlanPrice) -> Option<i64>| -> Vec<Option<i64>> {
        prices.iter().map(|one| one.from.and_then(read)).collect()
    };
    let to = |read: fn(PlanPrice) -> Option<i64>| -> Vec<Option<i64>> {
        prices.iter().map(|one| one.to.and_then(read)).collect()
    };
    sqlx::query(
        "INSERT INTO properties.price_list_changes (id, workspace_id, development_id, \
         price_list_id, changed_by_member_id, changed_at, floor_plan_id, from_price_cents, \
         from_down_payment_cents, from_installment_cents, to_price_cents, \
         to_down_payment_cents, to_installment_cents) \
         SELECT c.id, $1, $2, $3, $4, now(), c.plan, c.a, c.b, c.c, c.d, c.e, c.f \
         FROM unnest($5::uuid[], $6::uuid[], $7::bigint[], $8::bigint[], $9::bigint[], \
         $10::bigint[], $11::bigint[], $12::bigint[]) AS c (id, plan, a, b, c, d, e, f)",
    )
    .bind(write.workspace_id)
    .bind(write.development_id)
    .bind(write.price_list_id)
    .bind(write.member_id)
    .bind(prices.iter().map(|_| Uuid::now_v7()).collect::<Vec<_>>())
    .bind(
        prices
            .iter()
            .map(|one| one.floor_plan_id)
            .collect::<Vec<_>>(),
    )
    .bind(from(|price| Some(price.price_cents)))
    .bind(from(|price| price.down_payment_cents))
    .bind(from(|price| price.installment_cents))
    .bind(to(|price| Some(price.price_cents)))
    .bind(to(|price| price.down_payment_cents))
    .bind(to(|price| price.installment_cents))
    .execute(conn)
    .await?;
    Ok(())
}

/// Every price list written changes the version that the other pages have.
async fn finish(
    mut tx: Transaction<'_, Postgres>,
    kind: DevelopmentEventKind,
    write: &PriceListWrite,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.developments SET updated_at = now(), \
         catalog_version = catalog_version + 1 WHERE workspace_id = $1 AND id = $2",
    )
    .bind(write.workspace_id)
    .bind(write.development_id)
    .execute(&mut *tx)
    .await?;
    let event = Event {
        kind,
        workspace_id: write.workspace_id,
        development_id: write.development_id,
        sections: &[],
        floor_plan_id: None,
        price_list_id: Some(write.price_list_id),
        member_id: write.member_id,
    };
    record_event(&mut tx, event).await?;
    outbox::publish(&mut tx, &write.audit).await?;
    tx.commit().await?;
    Ok(())
}

impl PostgresPriceListRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl PriceListRepository for PostgresPriceListRepository {
    async fn find_action(
        &self,
        ids: (Uuid, Uuid),
        member_id: Uuid,
        action_id: Uuid,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let found: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, development_id, saved_by_member_id FROM properties.price_lists \
             WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(ids.0)
        .bind(action_id)
        .fetch_optional(&self.pool)
        .await?;
        match found {
            Some((id, development, author)) if (development, author) == (ids.1, member_id) => {
                Ok(Some(id))
            }
            Some(_) => Err(UseCaseError::NotFound("price list")),
            None => Ok(None),
        }
    }

    async fn save(
        &self,
        write: PriceListWrite,
        action_id: Uuid,
        content: &PriceListContent,
    ) -> Result<Uuid, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        let version = hold(&mut tx, &write).await?;
        // The same send, saved while this one waited for the development.
        let is_repeated: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.price_lists \
             WHERE workspace_id = $1 AND action_id = $2)",
        )
        .bind(write.workspace_id)
        .bind(action_id)
        .fetch_one(&mut *tx)
        .await?;
        if is_repeated {
            tx.rollback().await?;
            let ids = (write.workspace_id, write.development_id);
            let earlier = self.find_action(ids, write.member_id, action_id).await?;
            return earlier.ok_or(UseCaseError::NotFound("price list"));
        }
        check_version(&write, version)?;
        check_content(&mut tx, &write, content).await?;
        let inserted = sqlx::query(
            "INSERT INTO properties.price_lists (id, workspace_id, development_id, action_id, \
             starts_on, ends_on, saved_by_member_id, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, now()) \
             ON CONFLICT (workspace_id, action_id) DO NOTHING",
        )
        .bind(write.price_list_id)
        .bind(write.workspace_id)
        .bind(write.development_id)
        .bind(action_id)
        .bind(content.days.starts_on)
        .bind(content.days.ends_on)
        .bind(write.member_id)
        .execute(&mut *tx)
        .await?;
        // The same key, at the same instant, in another development.
        if inserted.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("price list"));
        }
        insert_prices(&mut tx, &write, content).await?;
        finish(tx, DevelopmentEventKind::PriceListAdded, &write).await?;
        Ok(write.price_list_id)
    }

    async fn find(
        &self,
        ids: (Uuid, Uuid),
        price_list_id: Uuid,
        today: Date,
    ) -> Result<Option<StoredPriceList>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        // Read first: a change in the middle leaves an old version here, which no write accepts.
        let catalog_version: Option<i64> = sqlx::query_scalar(
            "SELECT catalog_version FROM properties.developments \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL",
        )
        .bind(ids.0)
        .bind(ids.1)
        .fetch_optional(&mut *conn)
        .await?;
        let row: Option<ListRow> =
            sqlx::query_as(AssertSqlSafe(format!("{} AND l.id = $4", list_sql())))
                .bind(ids.0)
                .bind(ids.1)
                .bind(today)
                .bind(price_list_id)
                .fetch_optional(&mut *conn)
                .await?;
        let Some((catalog_version, row)) = catalog_version.zip(row) else {
            return Ok(None);
        };
        let (price_list, state) = row.shown(today);
        type Row = (Uuid, String, bool, i64, Option<i64>, Option<i64>);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT f.id, f.name, f.deleted_at IS NOT NULL, r.price_cents, r.down_payment_cents, \
             r.installment_cents FROM properties.price_list_prices r \
             JOIN properties.floor_plans f \
             ON f.workspace_id = r.workspace_id AND f.id = r.floor_plan_id \
             WHERE r.workspace_id = $1 AND r.price_list_id = $2 \
             AND (f.deleted_at IS NULL \
                  OR ($3 AND (f.deleted_at AT TIME ZONE 'America/Sao_Paulo')::date >= $4)) \
             ORDER BY f.bedrooms NULLS LAST, coalesce(f.private_area, f.total_area) NULLS LAST, \
             f.name_key, f.id",
        )
        .bind(ids.0)
        .bind(price_list_id)
        .bind(state == PriceListState::Earlier)
        .bind(price_list.starts_on)
        .fetch_all(&mut *conn)
        .await?;
        let prices = rows.into_iter().map(
            |(id, name, is_removed, price_cents, down_payment_cents, installment_cents)| {
                ListedPrice {
                    floor_plan_id: id,
                    floor_plan_name: name,
                    is_floor_plan_removed: is_removed,
                    price: PlanPrice {
                        price_cents,
                        down_payment_cents,
                        installment_cents,
                    },
                }
            },
        );
        Ok(Some(StoredPriceList {
            price_list,
            state,
            catalog_version,
            prices: prices.collect(),
        }))
    }

    async fn list(
        &self,
        ids: (Uuid, Uuid),
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<(PriceList, PriceListState)>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.price_lists \
             WHERE workspace_id = $1 AND development_id = $2",
        )
        .bind(ids.0)
        .bind(ids.1)
        .fetch_one(&self.pool)
        .await?;
        let sql = format!(
            "{} ORDER BY l.starts_on DESC LIMIT $4 OFFSET $5",
            list_sql()
        );
        let rows: Vec<ListRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(ids.0)
            .bind(ids.1)
            .bind(today)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let lists = rows.into_iter().map(|row| row.shown(today)).collect();
        Ok((lists, total.unsigned_abs()))
    }

    async fn correct(
        &self,
        write: PriceListWrite,
        content: &PriceListContent,
        corrections: &Corrections,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        check_version(&write, hold(&mut tx, &write).await?)?;
        check_content(&mut tx, &write, content).await?;
        sqlx::query(
            "UPDATE properties.price_lists SET starts_on = $4, ends_on = $5 \
             WHERE workspace_id = $1 AND development_id = $2 AND id = $3",
        )
        .bind(write.workspace_id)
        .bind(write.development_id)
        .bind(write.price_list_id)
        .bind(content.days.starts_on)
        .bind(content.days.ends_on)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM properties.price_list_prices r USING properties.floor_plans f \
             WHERE r.workspace_id = $1 AND r.development_id = $2 AND r.price_list_id = $3 \
             AND f.workspace_id = r.workspace_id AND f.id = r.floor_plan_id \
             AND f.deleted_at IS NULL",
        )
        .bind(write.workspace_id)
        .bind(write.development_id)
        .bind(write.price_list_id)
        .execute(&mut *tx)
        .await?;
        insert_prices(&mut tx, &write, content).await?;
        // The ones of removed floor plans count too.
        let has_price: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM properties.price_list_prices \
             WHERE workspace_id = $1 AND price_list_id = $2)",
        )
        .bind(write.workspace_id)
        .bind(write.price_list_id)
        .fetch_one(&mut *tx)
        .await?;
        if !has_price {
            return Err(without_price());
        }
        insert_changes(&mut tx, &write, corrections).await?;
        finish(tx, DevelopmentEventKind::PriceListCorrected, &write).await
    }

    async fn remove(&self, write: PriceListWrite) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        check_version(&write, hold(&mut tx, &write).await?)?;
        // Read here, because it may have started while this one waited.
        let today = clock::business_date(clock::now());
        let erased = sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM properties.price_lists l WHERE l.workspace_id = $1 \
             AND l.development_id = $2 AND l.id = $3 AND l.starts_on > $4 \
             AND NOT {STARTED_BEFORE_A_CORRECTION}"
        )))
        .bind(write.workspace_id)
        .bind(write.development_id)
        .bind(write.price_list_id)
        .bind(today)
        .execute(&mut *tx)
        .await?;
        if erased.rows_affected() == 0 {
            return Err(UseCaseError::Refused(
                "Esta tabela já começou e não pode ser removida.".into(),
            ));
        }
        finish(tx, DevelopmentEventKind::PriceListRemoved, &write).await
    }

    async fn list_changes(
        &self,
        ids: (Uuid, Uuid),
        price_list_id: Uuid,
        page: PageRequest,
    ) -> Result<(Vec<PriceListChange>, u64), UseCaseError> {
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM properties.price_list_changes \
             WHERE workspace_id = $1 AND development_id = $2 AND price_list_id = $3",
        )
        .bind(ids.0)
        .bind(ids.1)
        .bind(price_list_id)
        .fetch_one(&self.pool)
        .await?;
        let rows: Vec<ChangeRow> = sqlx::query_as(
            "SELECT f.name, c.* FROM properties.price_list_changes c \
             LEFT JOIN properties.floor_plans f \
             ON f.workspace_id = c.workspace_id AND f.id = c.floor_plan_id \
             WHERE c.workspace_id = $1 AND c.development_id = $2 AND c.price_list_id = $3 \
             ORDER BY c.changed_at DESC, c.id LIMIT $4 OFFSET $5",
        )
        .bind(ids.0)
        .bind(ids.1)
        .bind(price_list_id)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&self.pool)
        .await?;
        let changes = rows.into_iter().map(Into::into).collect();
        Ok((changes, total.unsigned_abs()))
    }

    async fn list_notices(
        &self,
        workspace_id: Uuid,
        today: Date,
        until: Date,
        page: PageRequest,
    ) -> Result<(Vec<PriceListNotice>, u64), UseCaseError> {
        const NOTICED: &str = "FROM properties.price_lists l JOIN properties.developments d \
             ON d.workspace_id = l.workspace_id AND d.id = l.development_id \
             WHERE l.workspace_id = $1 AND d.deleted_at IS NULL \
             AND l.starts_on <= $2 AND l.ends_on <= $3 \
             AND NOT EXISTS (SELECT 1 FROM properties.price_lists newer \
                  WHERE newer.workspace_id = l.workspace_id \
                  AND newer.development_id = l.development_id AND newer.starts_on > l.starts_on) \
             AND EXISTS (SELECT 1 FROM properties.floor_plans f \
                  WHERE f.workspace_id = l.workspace_id AND f.development_id = l.development_id \
                  AND f.deleted_at IS NULL AND f.availability <> 'unavailable')";
        let count = AssertSqlSafe(format!("SELECT count(*) {NOTICED}"));
        let total: i64 = sqlx::query_scalar(count)
            .bind(workspace_id)
            .bind(today)
            .bind(until)
            .fetch_one(&self.pool)
            .await?;
        let sql = format!(
            "SELECT d.id, d.name, l.ends_on {NOTICED} ORDER BY l.ends_on, d.id LIMIT $4 OFFSET $5"
        );
        let rows: Vec<(Uuid, String, Date)> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(today)
            .bind(until)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let notices =
            rows.into_iter().map(
                |(development_id, development_name, ends_on)| PriceListNotice {
                    development_id,
                    development_name,
                    ends_on,
                },
            );
        Ok((notices.collect(), total.unsigned_abs()))
    }
}
