use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::property_row::stored;
use super::reserved_deals::ReservedDeals;
use crate::application::repositories::traits::{
    ReservedUnit, UnitChange, UnitEvent, UnitFilter, UnitRepository,
};
use crate::enterprise::entities::{
    DealStanding, Reservation, Unit, UnitAction, UnitData, UnitRecord, deal_ended, not_reserved,
};
use crate::enterprise::value_objects::UnitEventKind;

pub struct PostgresUnitRepository {
    pool: PgPool,
    deals: Arc<dyn ReservedDeals>,
}

const UNIT: &str = "SELECT u.id, u.workspace_id, u.development_id, d.name AS development_name, u.version, \
     u.floor_plan_id, u.block, u.number, u.floor, u.price_cents, u.checked_on, \
     u.sold_at IS NOT NULL AS is_sold, u.deleted_at IS NOT NULL AS is_removed, \
     r.id AS reservation_id, r.deal_id, r.ends_at \
     FROM properties.units u \
     JOIN properties.developments d ON d.workspace_id = u.workspace_id AND d.id = u.development_id \
     LEFT JOIN properties.unit_reservations r ON r.workspace_id = u.workspace_id AND r.unit_id = u.id \
     AND r.closed_at IS NULL \
     WHERE u.workspace_id = $1 AND d.deleted_at IS NULL";

#[derive(sqlx::FromRow)]
struct UnitRow {
    id: Uuid,
    workspace_id: Uuid,
    development_id: Uuid,
    development_name: String,
    version: i64,
    floor_plan_id: Uuid,
    block: Option<String>,
    number: String,
    floor: Option<String>,
    price_cents: Option<i64>,
    checked_on: Date,
    is_sold: bool,
    is_removed: bool,
    reservation_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    ends_at: Option<OffsetDateTime>,
}

impl PostgresUnitRepository {
    pub fn new(pool: PgPool, deals: Arc<dyn ReservedDeals>) -> Self {
        Self { pool, deals }
    }

    /// Without a reader, the deals are told: only for who writes.
    async fn complete(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        reader: Option<&Actor>,
        rows: Vec<UnitRow>,
    ) -> Result<Vec<ReservedUnit>, UseCaseError> {
        let reserved = rows.iter().filter_map(|row| Some((row.deal_id?, row.id)));
        let reserved: Vec<(Uuid, Uuid)> = reserved.collect();
        let ids: Vec<Uuid> = reserved.iter().map(|(deal_id, _)| *deal_id).collect();
        let (standings, seen) = match ids.is_empty() {
            true => (Vec::new(), Vec::new()),
            false => (
                self.deals.standing(conn, workspace_id, &reserved).await?,
                match reader {
                    Some(actor) => self.deals.seen(conn, actor, &ids).await?,
                    None => ids,
                },
            ),
        };
        let standing_of = |deal_id: Option<Uuid>| {
            let known = standings.iter().find(|(id, _)| Some(*id) == deal_id);
            known.map_or(DealStanding::Gone, |(_, standing)| *standing)
        };
        let units = rows.into_iter().map(|row| ReservedUnit {
            development_name: row.development_name,
            unit: Unit::restore(UnitRecord {
                reservation: row
                    .reservation_id
                    .zip(row.ends_at)
                    .map(|(id, ends_at)| Reservation {
                        id,
                        deal_id: row.deal_id.filter(|id| seen.contains(id)),
                        ends_at,
                        deal: standing_of(row.deal_id),
                    }),
                id: row.id,
                workspace_id: row.workspace_id,
                development_id: row.development_id,
                version: row.version,
                checked_on: row.checked_on,
                is_sold: row.is_sold,
                is_removed: row.is_removed,
                data: UnitData {
                    floor_plan_id: row.floor_plan_id,
                    block: row.block,
                    number: row.number,
                    floor: row.floor,
                    price_cents: row.price_cents,
                },
            }),
        });
        Ok(units.collect())
    }

    async fn read(
        &self,
        conn: &mut PgConnection,
        workspace_id: Uuid,
        reader: Option<&Actor>,
        ids: (Uuid, Uuid),
    ) -> Result<Option<Unit>, UseCaseError> {
        let sql = format!("{UNIT} AND u.development_id = $2 AND u.id = $3");
        let row = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(ids.0)
            .bind(ids.1)
            .fetch_optional(&mut *conn)
            .await?;
        let rows = row.into_iter().collect();
        let found = self.complete(conn, workspace_id, reader, rows).await?.pop();
        Ok(found.map(|found| found.unit))
    }

    /// Whoever may reserve releases what has no deal any more, or nobody could.
    async fn refuse_unseen_release(
        &self,
        conn: &mut PgConnection,
        change: &UnitChange,
        reservation: Option<Reservation>,
    ) -> Result<(), UseCaseError> {
        let deal_id = reservation
            .filter(|one| one.deal != DealStanding::Gone && change.action == UnitAction::Release)
            .and_then(|one| one.deal_id);
        let Some(deal_id) = deal_id else {
            return Ok(());
        };
        let seen = self.deals.seen(conn, &change.actor, &[deal_id]).await?;
        match seen.is_empty() {
            true => Err(UseCaseError::Refused(
                "Esta reserva é de um negócio que você não vê. Só quem vê o negócio pode liberar."
                    .into(),
            )),
            false => Ok(()),
        }
    }

    /// The deal comes before the development and the unit. The one of a renewal is read before it is held, and
    /// asked again with the unit locked.
    async fn hold_deal(
        &self,
        conn: &mut PgConnection,
        change: &UnitChange,
    ) -> Result<Option<Uuid>, UseCaseError> {
        let unit_id = change.ids.1;
        let (deal_id, refusal) = match &change.action {
            UnitAction::Reserve { deal_id, .. } => (
                *deal_id,
                UseCaseError::Refused(
                    "Para reservar, o negócio precisa estar aberto e com esta unidade.".into(),
                ),
            ),
            UnitAction::Renew(_) => {
                let reserved: Option<Option<Uuid>> = sqlx::query_scalar(
                    "SELECT deal_id FROM properties.unit_reservations \
                     WHERE workspace_id = $1 AND unit_id = $2 AND closed_at IS NULL",
                )
                .bind(change.actor.workspace_id())
                .bind(unit_id)
                .fetch_optional(&mut *conn)
                .await?;
                let deal_id = reserved.ok_or_else(not_reserved)?.ok_or_else(deal_ended)?;
                (deal_id, deal_ended())
            }
            _ => return Ok(None),
        };
        match self
            .deals
            .hold(conn, &change.actor, deal_id, unit_id)
            .await?
        {
            true => Ok(Some(deal_id)),
            false => Err(refusal),
        }
    }
}

/// Every write of a unit takes its development first, so none is written while the development or a plan leaves.
async fn lock_development(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.developments \
         WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or(UseCaseError::NotFound("development"))
}

async fn check_place(conn: &mut PgConnection, unit: &UnitRecord) -> Result<(), UseCaseError> {
    let (has_plan, is_taken): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM properties.floor_plans WHERE workspace_id = $1 \
         AND development_id = $2 AND id = $3 AND deleted_at IS NULL), \
         EXISTS (SELECT 1 FROM properties.units WHERE workspace_id = $1 AND development_id = $2 \
         AND id <> $4 AND deleted_at IS NULL AND block_key = properties.search_key(coalesce($5, '')) \
         AND number_key = properties.search_key($6))",
    )
    .bind(unit.workspace_id)
    .bind(unit.development_id)
    .bind(unit.data.floor_plan_id)
    .bind(unit.id)
    .bind(&unit.data.block)
    .bind(&unit.data.number)
    .fetch_one(conn)
    .await?;
    if !has_plan {
        return Err(UseCaseError::validation(
            "floor_plan_id",
            "A planta desta unidade não está mais neste empreendimento.",
        ));
    }
    match is_taken {
        true => Err(UseCaseError::validation(
            "number",
            "Já existe uma unidade com este bloco e número.",
        )),
        false => Ok(()),
    }
}

async fn record_event(
    conn: &mut PgConnection,
    unit: &UnitRecord,
    event: &UnitEvent,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO properties.unit_history (id, workspace_id, unit_id, kind, from_ends_at, \
         to_ends_at, changed_by_member_id, changed_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::now_v7())
    .bind(unit.workspace_id)
    .bind(unit.id)
    .bind(event.kind.as_str())
    .bind(event.from_ends_at)
    .bind(event.to_ends_at)
    .bind(event.changed_by_member_id)
    .bind(event.changed_at)
    .execute(conn)
    .await?;
    Ok(())
}

async fn write_reservation(
    conn: &mut PgConnection,
    change: &UnitChange,
    before: Option<Reservation>,
    after: Option<Reservation>,
) -> Result<(), UseCaseError> {
    let workspace_id = change.actor.workspace_id();
    if let Some(before) = before
        && after.is_none_or(|after| after.id != before.id)
    {
        let closed_as = match change.action {
            UnitAction::Reserve { .. } => "replaced",
            UnitAction::Sell => "sold",
            _ => "released",
        };
        sqlx::query(
            "UPDATE properties.unit_reservations SET closed_at = $3, closed_as = $4 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(before.id)
        .bind(change.at)
        .bind(closed_as)
        .execute(&mut *conn)
        .await?;
    }
    let Some(after) = after else {
        return Ok(());
    };
    let UnitAction::Reserve { action_id, .. } = change.action else {
        sqlx::query(
            "UPDATE properties.unit_reservations SET ends_at = $3 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(after.id)
        .bind(after.ends_at)
        .execute(conn)
        .await?;
        return Ok(());
    };
    // The deal may be reserving in another development at this instant, and the index sees it.
    let written = sqlx::query(
        "INSERT INTO properties.unit_reservations (id, workspace_id, unit_id, deal_id, action_id, \
         reserved_by_member_id, created_at, ends_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT DO NOTHING",
    )
    .bind(after.id)
    .bind(workspace_id)
    .bind(change.ids.1)
    .bind(after.deal_id)
    .bind(action_id)
    .bind(change.member_id)
    .bind(change.at)
    .bind(after.ends_at)
    .execute(conn)
    .await?;
    match written.rows_affected() {
        0 => Err(UseCaseError::Refused(
            "Este negócio ainda tem a reserva de outra unidade. Libere aquela antes.".into(),
        )),
        _ => Ok(()),
    }
}

#[async_trait]
impl UnitRepository for PostgresUnitRepository {
    async fn add(
        &self,
        unit: &Unit,
        member_id: Uuid,
        action_id: Uuid,
        audit: OutboxEvent,
    ) -> Result<Uuid, UseCaseError> {
        let record = unit.record();
        let mut tx = self.pool.begin().await?;
        lock_development(&mut tx, record.workspace_id, record.development_id).await?;
        let first: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, development_id, added_by_member_id FROM properties.units \
             WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(record.workspace_id)
        .bind(action_id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id, development_id, added_by)) = first {
            return match (development_id, added_by) == (record.development_id, member_id) {
                true => Ok(id),
                false => Err(UseCaseError::NotFound("unit")),
            };
        }
        check_place(&mut tx, record).await?;
        let data = &record.data;
        let at: OffsetDateTime = sqlx::query_scalar(
            "INSERT INTO properties.units (id, workspace_id, development_id, floor_plan_id, action_id, \
             added_by_member_id, block, number, floor, price_cents, checked_on, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, now()) RETURNING created_at",
        )
        .bind(record.id)
        .bind(record.workspace_id)
        .bind(record.development_id)
        .bind(data.floor_plan_id)
        .bind(action_id)
        .bind(member_id)
        .bind(&data.block)
        .bind(&data.number)
        .bind(&data.floor)
        .bind(data.price_cents)
        .bind(record.checked_on)
        .fetch_one(&mut *tx)
        .await?;
        let event = UnitEvent {
            kind: UnitEventKind::Added,
            from_ends_at: None,
            to_ends_at: None,
            changed_by_member_id: member_id,
            changed_at: at,
        };
        record_event(&mut tx, record, &event).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(record.id)
    }

    async fn find(&self, actor: &Actor, ids: (Uuid, Uuid)) -> Result<Option<Unit>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        self.read(&mut conn, actor.workspace_id(), Some(actor), ids)
            .await
    }

    async fn list(
        &self,
        actor: &Actor,
        development_id: Uuid,
        filter: UnitFilter,
        page: PageRequest,
    ) -> Result<(Vec<Unit>, u64), UseCaseError> {
        const FILTER: &str = "AND u.development_id = $2 AND (u.deleted_at IS NOT NULL) = $3 \
             AND ($4::uuid IS NULL OR u.floor_plan_id = $4)";
        let mut conn = self.pool.acquire().await?;
        let sql = format!("SELECT count(*) FROM ({UNIT} {FILTER}) counted");
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(sql))
            .bind(actor.workspace_id())
            .bind(development_id)
            .bind(filter.is_removed)
            .bind(filter.floor_plan_id)
            .fetch_one(&mut *conn)
            .await?;
        // The ones with a reservation first, by its end, and then 9 before 10.
        let sql = format!(
            "{UNIT} {FILTER} ORDER BY r.ends_at NULLS LAST, u.block_key, \
             char_length(u.number_key), u.number_key, u.id LIMIT $5 OFFSET $6"
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(actor.workspace_id())
            .bind(development_id)
            .bind(filter.is_removed)
            .bind(filter.floor_plan_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&mut *conn)
            .await?;
        let units = self.complete(&mut conn, actor.workspace_id(), Some(actor), rows);
        let units = units.await?.into_iter().map(|found| found.unit);
        Ok((units.collect(), total.unsigned_abs()))
    }

    async fn save(&self, change: UnitChange) -> Result<(), UseCaseError> {
        let workspace_id = change.actor.workspace_id();
        let mut tx = self.pool.begin().await?;
        let held = self.hold_deal(&mut tx, &change).await?;
        lock_development(&mut tx, workspace_id, change.ids.0).await?;
        sqlx::query(
            "SELECT 1 FROM properties.units \
             WHERE workspace_id = $1 AND development_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(workspace_id)
        .bind(change.ids.0)
        .bind(change.ids.1)
        .execute(&mut *tx)
        .await?;
        if let UnitAction::Reserve {
            action_id, deal_id, ..
        } = change.action
        {
            let first: Option<(Uuid, Option<Uuid>, Uuid)> = sqlx::query_as(
                "SELECT unit_id, deal_id, reserved_by_member_id FROM properties.unit_reservations \
                 WHERE workspace_id = $1 AND action_id = $2",
            )
            .bind(workspace_id)
            .bind(action_id)
            .fetch_optional(&mut *tx)
            .await?;
            if let Some(first) = first {
                return match first == (change.ids.1, Some(deal_id), change.member_id) {
                    true => Ok(()),
                    false => Err(UseCaseError::Conflict("reservation".into())),
                };
            }
        }
        let before = self.read(&mut tx, workspace_id, None, change.ids).await?;
        let before = before.ok_or(UseCaseError::NotFound("unit"))?;
        let after = before.after(change.version, &change.action, change.at)?;
        self.refuse_unseen_release(&mut tx, &change, before.record().reservation)
            .await?;
        let (before, after) = (before.record(), after.record());
        let deal_of = |unit: &UnitRecord| unit.reservation.and_then(|one| one.deal_id);
        if held.is_some() && deal_of(after) != held {
            return Err(UseCaseError::Conflict("reservation".into()));
        }
        // shortcut: a deal that takes the unit at this same instant is not seen, since linking holds no unit; hold it
        // there when somebody finds a unit in a deal of another floor plan.
        if before.data.floor_plan_id != after.data.floor_plan_id
            && self.deals.has_open(&mut tx, workspace_id, after.id).await?
        {
            return Err(UseCaseError::Refused(
                "Um negócio aberto está com esta unidade. Tire a unidade do negócio antes de trocar a planta."
                    .into(),
            ));
        }
        if matches!(change.action, UnitAction::Change(_) | UnitAction::Restore) {
            check_place(&mut tx, after).await?;
        }
        let data = &after.data;
        sqlx::query(
            "UPDATE properties.units SET version = $3, floor_plan_id = $4, block = $5, number = $6, \
             floor = $7, price_cents = $8, checked_on = $9, \
             sold_at = CASE WHEN $10 THEN coalesce(sold_at, $13) END, \
             deleted_at = CASE WHEN $11 THEN $13 END, \
             removed_by_member_id = CASE WHEN $11 THEN $12::uuid END \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(after.id)
        .bind(after.version)
        .bind(data.floor_plan_id)
        .bind(&data.block)
        .bind(&data.number)
        .bind(&data.floor)
        .bind(data.price_cents)
        .bind(after.checked_on)
        .bind(after.is_sold)
        .bind(after.is_removed)
        .bind(change.member_id)
        .bind(change.at)
        .execute(&mut *tx)
        .await?;
        if before.reservation != after.reservation {
            write_reservation(&mut tx, &change, before.reservation, after.reservation).await?;
        }
        let end_of = |unit: &UnitRecord| unit.reservation.map(|one| one.ends_at);
        let event = |kind, from_ends_at, to_ends_at| UnitEvent {
            kind,
            from_ends_at,
            to_ends_at,
            changed_by_member_id: change.member_id,
            changed_at: change.at,
        };
        let (mut from, to) = (end_of(before), end_of(after));
        if from.is_some() && matches!(change.action, UnitAction::Reserve { .. }) {
            let replaced = event(UnitEventKind::Replaced, from.take(), None);
            record_event(&mut tx, after, &replaced).await?;
        }
        record_event(&mut tx, after, &event(change.action.kind(), from, to)).await?;
        outbox::publish(&mut tx, &change.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_history(
        &self,
        workspace_id: Uuid,
        ids: (Uuid, Uuid),
        page: PageRequest,
    ) -> Result<(Vec<UnitEvent>, u64), UseCaseError> {
        const EVENTS: &str = "FROM properties.unit_history h JOIN properties.units u \
             ON u.workspace_id = h.workspace_id AND u.id = h.unit_id \
             WHERE h.workspace_id = $1 AND u.development_id = $2 AND h.unit_id = $3";
        let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {EVENTS}")))
            .bind(workspace_id)
            .bind(ids.0)
            .bind(ids.1)
            .fetch_one(&self.pool)
            .await?;
        let sql = format!(
            "SELECT h.kind, h.from_ends_at, h.to_ends_at, h.changed_by_member_id, h.changed_at {EVENTS} \
             ORDER BY h.changed_at DESC, h.id DESC LIMIT $4 OFFSET $5"
        );
        type Row = (
            String,
            Option<OffsetDateTime>,
            Option<OffsetDateTime>,
            Uuid,
            OffsetDateTime,
        );
        let rows: Vec<Row> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(ids.0)
            .bind(ids.1)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let events = rows.into_iter().map(|(kind, from, to, member_id, at)| {
            Ok(UnitEvent {
                kind: stored("unit_history.kind", UnitEventKind::parse(&kind))?,
                from_ends_at: from,
                to_ends_at: to,
                changed_by_member_id: member_id,
                changed_at: at,
            })
        });
        Ok((
            events.collect::<Result<_, UseCaseError>>()?,
            total.unsigned_abs(),
        ))
    }

    async fn list_reserved(&self, actor: &Actor) -> Result<Vec<ReservedUnit>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let sql = format!(
            "{UNIT} AND u.deleted_at IS NULL AND r.id IS NOT NULL ORDER BY r.ends_at, u.id"
        );
        let rows = sqlx::query_as(AssertSqlSafe(sql))
            .bind(actor.workspace_id())
            .fetch_all(&mut *conn)
            .await?;
        self.complete(&mut conn, actor.workspace_id(), Some(actor), rows)
            .await
    }
}

/// Removing a development closes what expired in it. It is refused while a deal that goes on has a unit of it, and
/// while nobody answered the reservation of a deal that was won, also past its end.
/// The development is locked. Its units come before their reservations, as when a customer is erased.
pub async fn close_reservations(
    conn: &mut PgConnection,
    deals: &dyn ReservedDeals,
    (workspace_id, development_id): (Uuid, Uuid),
    member_id: Uuid,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "SELECT 1 FROM properties.units u WHERE u.workspace_id = $1 AND u.development_id = $2 \
         AND EXISTS (SELECT 1 FROM properties.unit_reservations r WHERE r.workspace_id = u.workspace_id \
         AND r.unit_id = u.id AND r.closed_at IS NULL) ORDER BY u.id FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(development_id)
    .execute(&mut *conn)
    .await?;
    let reserved: Vec<(Uuid, Uuid, bool)> = sqlx::query_as(
        "SELECT r.deal_id, r.unit_id, r.ends_at > now() FROM properties.unit_reservations r JOIN properties.units u \
         ON u.workspace_id = r.workspace_id AND u.id = r.unit_id \
         WHERE r.workspace_id = $1 AND u.development_id = $2 AND r.closed_at IS NULL \
         AND r.deal_id IS NOT NULL",
    )
    .bind(workspace_id)
    .bind(development_id)
    .fetch_all(&mut *conn)
    .await?;
    let pairs: Vec<_> = reserved
        .iter()
        .map(|(deal, unit, _)| (*deal, *unit))
        .collect();
    let standings = match pairs.is_empty() {
        true => Vec::new(),
        false => deals.standing(conn, workspace_id, &pairs).await?,
    };
    if standings.iter().any(|(_, one)| *one == DealStanding::Won) {
        return Err(UseCaseError::Refused(
            "O negócio de uma unidade deste empreendimento foi fechado. Marque a unidade como vendida ou libere a reserva antes de remover."
                .into(),
        ));
    }
    let in_time = |deal: &Uuid| {
        reserved
            .iter()
            .any(|(id, _, in_time)| id == deal && *in_time)
    };
    if standings
        .iter()
        .any(|(deal, one)| *one == DealStanding::Open && in_time(deal))
    {
        return Err(UseCaseError::Refused(
            "Há uma unidade reservada neste empreendimento. Libere a reserva antes de remover."
                .into(),
        ));
    }
    sqlx::query(
        "WITH closed AS (UPDATE properties.unit_reservations r SET closed_at = now(), closed_as = 'released' \
         FROM properties.units u WHERE u.workspace_id = r.workspace_id AND u.id = r.unit_id \
         AND r.workspace_id = $1 AND u.development_id = $2 AND r.closed_at IS NULL \
         RETURNING r.unit_id, r.ends_at) \
         INSERT INTO properties.unit_history (id, workspace_id, unit_id, kind, from_ends_at, \
         changed_by_member_id, changed_at) \
         SELECT gen_random_uuid(), $1, unit_id, 'released', ends_at, $3, now() FROM closed",
    )
    .bind(workspace_id)
    .bind(development_id)
    .bind(member_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The development of the floor plan is locked.
pub async fn refuse_plan_with_units(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    floor_plan_id: Uuid,
) -> Result<(), UseCaseError> {
    let has_units: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM properties.units \
         WHERE workspace_id = $1 AND floor_plan_id = $2 AND deleted_at IS NULL)",
    )
    .bind(workspace_id)
    .bind(floor_plan_id)
    .fetch_one(conn)
    .await?;
    match has_units {
        true => Err(UseCaseError::Refused(
            "Há unidades nesta planta. Remova as unidades antes de remover a planta.".into(),
        )),
        false => Ok(()),
    }
}
