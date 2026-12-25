#[cfg(test)]
mod tests;

use std::sync::Arc;

use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use super::owner_lock::{NamedCustomer, OwnerLock};
use super::ownership::list_named;
use super::postgres_property_repository::{insert_event, touch};
use super::property_row::stored;
use super::seen_by::{bind_seen, seen as seen_by};
use super::write_door::{WriteDoor, lock_property};
use crate::application::repositories::traits::{
    ListedSideRequest, NO_LONGER_OPEN, NOT_THIS_SIDE_NOW, PropertyChange, SideRequestFilter,
    SideRequestRepository,
};
use crate::application::scope::{Scope, SeenBy, Writer};
use crate::enterprise::entities::{PropertyRecord, SideChange, SideRequest, property_code};
use crate::enterprise::value_objects::{BelongsTo, HistoryKind, Section, SideRequestStatus};

const ALREADY_OPEN: &str = "Já existe um pedido aberto para este imóvel.";

const SELECT: &str = "SELECT r.id, r.property_id, r.belongs_to, r.captor_member_id, \
     r.requested_by_member_id, r.status, r.created_at, r.answered_at, r.answered_by_member_id, \
     p.code_number, p.title";
const FROM: &str = "FROM properties.side_requests r JOIN properties.properties p \
     ON p.workspace_id = r.workspace_id AND p.id = r.property_id WHERE r.workspace_id = $1";

pub struct PostgresSideRequestRepository {
    pool: PgPool,
    door: WriteDoor,
    owner_lock: Arc<dyn OwnerLock>,
}

#[derive(sqlx::FromRow)]
struct RequestRow {
    id: Uuid,
    property_id: Uuid,
    belongs_to: String,
    captor_member_id: Uuid,
    requested_by_member_id: Uuid,
    status: String,
    created_at: OffsetDateTime,
    answered_at: Option<OffsetDateTime>,
    answered_by_member_id: Option<Uuid>,
    code_number: i32,
    title: String,
}

impl TryFrom<RequestRow> for ListedSideRequest {
    type Error = UseCaseError;

    fn try_from(row: RequestRow) -> Result<Self, Self::Error> {
        let to = BelongsTo::parse(&row.belongs_to);
        let status = SideRequestStatus::parse(&row.status);
        Ok(Self {
            request: SideRequest {
                id: row.id,
                property_id: row.property_id,
                change: SideChange {
                    to: stored("side_requests.belongs_to", to)?,
                    captor_member_id: row.captor_member_id,
                    requested_by: row.requested_by_member_id,
                },
                status: stored("side_requests.status", status)?,
                created_at: row.created_at,
                answered_at: row.answered_at,
                answered_by: row.answered_by_member_id,
            },
            code: property_code(row.code_number),
            title: row.title,
        })
    }
}

/// Who sees only the overview is told of no request, not even that this one existed.
async fn lock(
    conn: &mut PgConnection,
    actor: &Actor,
    property: &PropertyRecord,
) -> Result<(), UseCaseError> {
    let writer = Writer::of(actor, property);
    match lock_property(conn, &writer, property.id).await {
        Ok(held) if held.is_closed => Err(UseCaseError::Conflict("property".into())),
        Ok(_) => Ok(()),
        Err(UseCaseError::Forbidden) => Err(UseCaseError::NotFound("property")),
        Err(error) => Err(error),
    }
}

/// With the property locked: whoever opens, answers or cancels one waits for it.
async fn answer(
    conn: &mut PgConnection,
    actor: &Actor,
    request: &SideRequest,
    status: SideRequestStatus,
) -> Result<(), UseCaseError> {
    let answered = sqlx::query(
        "UPDATE properties.side_requests SET status = $4, answered_at = now(), \
         answered_by_member_id = $5 \
         WHERE workspace_id = $1 AND property_id = $2 AND id = $3 AND status = 'open'",
    )
    .bind(actor.workspace_id())
    .bind(request.property_id)
    .bind(request.id)
    .bind(status.as_str())
    .bind(actor.agency_member_id())
    .execute(conn)
    .await?;
    match answered.rows_affected() {
        0 => Err(UseCaseError::Refused(NO_LONGER_OPEN.into())),
        _ => Ok(()),
    }
}

/// Who is missing from `named` counts against it. The checks are always all done, so that neither the answer nor its time tells which one refused.
fn may_change(
    change: &SideChange,
    owners: &[Uuid],
    people: &[Uuid],
    named: &[NamedCustomer],
) -> bool {
    let has = |id: &Uuid, is: &dyn Fn(&NamedCustomer) -> bool| {
        named.iter().any(|one| one.id == *id && is(one))
    };
    let held = owners.iter().filter(|id| !has(id, &|one| !one.is_held));
    let captor = Some(change.captor_member_id);
    let by_another = people
        .iter()
        .filter(|id| !has(id, &|one| one.brought_by == captor));
    let (held, by_another) = (held.count(), by_another.count());
    held == 0 && (change.to == BelongsTo::Agency || by_another == 0)
}

async fn owners_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_id: Uuid,
) -> Result<Vec<Uuid>, UseCaseError> {
    let owners =
        "SELECT contact_id FROM properties.owners WHERE workspace_id = $1 AND property_id = $2";
    let owners = sqlx::query_scalar(owners)
        .bind(workspace_id)
        .bind(property_id);
    Ok(owners.fetch_all(conn).await?)
}

fn refused() -> UseCaseError {
    UseCaseError::Refused(NOT_THIS_SIDE_NOW.into())
}

impl PostgresSideRequestRepository {
    pub fn new(door: impl Into<WriteDoor>, owner_lock: Arc<dyn OwnerLock>) -> Self {
        let door = door.into();
        Self {
            pool: door.pool.clone(),
            door,
            owner_lock,
        }
    }
}

#[async_trait]
impl SideRequestRepository for PostgresSideRequestRepository {
    async fn find(
        &self,
        workspace_id: Uuid,
        property_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ListedSideRequest>, UseCaseError> {
        let sql = format!("{SELECT} {FROM} AND r.property_id = $2 AND r.id = $3");
        let row: Option<RequestRow> = sqlx::query_as(AssertSqlSafe(sql))
            .bind(workspace_id)
            .bind(property_id)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(TryInto::try_into).transpose()
    }

    async fn list(
        &self,
        seen: SeenBy,
        filter: SideRequestFilter,
        page: PageRequest,
    ) -> Result<(Vec<ListedSideRequest>, u64), UseCaseError> {
        // The same as `SideChange::can_answer`, which a test compares with it.
        let filtered = format!(
            "{FROM} AND p.deleted_at IS NULL AND {} \
             AND ($4::uuid IS NULL OR r.property_id = $4) AND ($5::text IS NULL OR r.status = $5) \
             AND ($6::uuid IS NULL OR r.status = 'open' \
             AND CASE WHEN r.requested_by_member_id = r.captor_member_id \
             THEN $7 AND r.captor_member_id <> $6 ELSE r.captor_member_id = $6 END)",
            seen_by("p", 2)
        );
        macro_rules! bind_filter {
            ($query:expr) => {
                bind_seen!($query.bind(seen.workspace_id), seen)
                    .bind(filter.property_id)
                    .bind(filter.status.map(SideRequestStatus::as_str))
                    .bind(filter.answerable_by.map(|who| who.id))
                    .bind(filter.answerable_by.is_some_and(|who| who.is_manager))
            };
        }
        let total = sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) {filtered}")));
        let total: i64 = bind_filter!(total).fetch_one(&self.pool).await?;
        let rows = sqlx::query_as(AssertSqlSafe(format!(
            "{SELECT} {filtered} ORDER BY r.status = 'open' DESC, r.created_at DESC, r.id DESC \
             LIMIT $8 OFFSET $9"
        )));
        let rows: Vec<RequestRow> = bind_filter!(rows)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(&self.pool)
            .await?;
        let requests = rows.into_iter().map(TryInto::try_into);
        Ok((requests.collect::<Result<_, _>>()?, total.unsigned_abs()))
    }

    async fn open(
        &self,
        actor: &Actor,
        property: &PropertyRecord,
        request: &SideRequest,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let (workspace_id, change) = (actor.workspace_id(), &request.change);
        let mut tx = self.door.open(actor).await?;
        lock(&mut tx, actor, property).await?;
        sqlx::query(
            "INSERT INTO properties.side_requests (id, workspace_id, property_id, belongs_to, \
             captor_member_id, requested_by_member_id, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(request.id)
        .bind(workspace_id)
        .bind(property.id)
        .bind(change.to.as_str())
        .bind(change.captor_member_id)
        .bind(change.requested_by)
        .bind(request.created_at)
        .execute(&mut *tx)
        .await
        .map_err(|error| match &error {
            sqlx::Error::Database(database)
                if database.constraint() == Some("side_requests_open_unique") =>
            {
                UseCaseError::Refused(ALREADY_OPEN.into())
            }
            _ => error.into(),
        })?;
        // Only an early warning. Nobody is held, because the property already is: who accepts asks again.
        let owners = owners_of(&mut tx, workspace_id, property.id).await?;
        let people = list_named(&mut tx, workspace_id, property.id).await?;
        let named = self
            .owner_lock
            .read_named(&mut tx, workspace_id, &people, false)
            .await?;
        if !may_change(change, &owners, &people, &named) {
            return Err(refused());
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn accept(
        &self,
        actor: &Actor,
        request: &SideRequest,
        change: PropertyChange,
    ) -> Result<(), UseCaseError> {
        let (before, after) = (change.before.record(), change.after.record());
        let (workspace_id, side) = (actor.workspace_id(), &request.change);
        let captor = Some(side.captor_member_id);
        let (mut tx, receiver) = self.door.open_to(actor, captor).await?;
        let people = list_named(&mut tx, workspace_id, after.id).await?;
        let named = self
            .owner_lock
            .read_named(&mut tx, workspace_id, &people, true)
            .await?;
        lock(&mut tx, actor, before).await?;
        answer(&mut tx, actor, request, SideRequestStatus::Accepted).await?;
        // Somebody entered or left while the customers were awaited, and was not held.
        if list_named(&mut tx, workspace_id, after.id).await? != people {
            return Err(UseCaseError::Conflict("property".into()));
        }
        let owners = owners_of(&mut tx, workspace_id, after.id).await?;
        let captures =
            receiver.is_some_and(|receiver| Scope::from(&receiver).captor_id().is_some());
        let fits = may_change(side, &owners, &people, &named);
        if !fits || (side.to == BelongsTo::Captor && !captures) {
            return Err(refused());
        }
        touch(&mut tx, before.version, after).await?;
        sqlx::query(
            "UPDATE properties.properties SET belongs_to = $3 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(after.id)
        .bind(side.to.as_str())
        .execute(&mut *tx)
        .await?;
        let (kind, sections) = (HistoryKind::Updated, [Section::Side]);
        let member_id = Some(change.member_id);
        insert_event(&mut tx, kind, None, &sections, after, member_id).await?;
        outbox::publish(&mut tx, &change.audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn close(
        &self,
        actor: &Actor,
        property: &PropertyRecord,
        request: &SideRequest,
        status: SideRequestStatus,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.door.open(actor).await?;
        lock(&mut tx, actor, property).await?;
        answer(&mut tx, actor, request, status).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}

/// With the property locked. What was asked is about a captor or a property that is no longer there.
pub(super) async fn cancel_open(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    property_ids: &[Uuid],
    member_id: Option<Uuid>,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "UPDATE properties.side_requests SET status = 'cancelled', answered_at = now(), \
         answered_by_member_id = $3 \
         WHERE workspace_id = $1 AND property_id = ANY ($2) AND status = 'open'",
    )
    .bind(workspace_id)
    .bind(property_ids)
    .bind(member_id)
    .execute(conn)
    .await?;
    Ok(())
}
