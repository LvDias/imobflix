use async_trait::async_trait;
use shared_kernel::{Actor, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::postgres::{PgArguments, PgQueryResult};
use sqlx::{Arguments, PgConnection, PgPool, Postgres, QueryBuilder};
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time};
use uuid::Uuid;

use super::activities;
use super::hold_facts;
use super::membership;
use super::scope::{push_sees_target, sees_contact, shown_name};
use super::targets::{self, visible};
use crate::application::attempt::Attempt;
use crate::application::repositories::traits::{
    FollowUpAssignee, FollowUpFilter, FollowUpRecord, FollowUpRepository, FollowUpWhen, VisitState,
    Visits,
};
use crate::application::scope::Scope;
use crate::application::usecases::follow_up::{assignee_without_access, changed_elsewhere};
use crate::enterprise::entities::{Activity, FollowUp, FollowUpData, Visit};

/// `member` is the parameter with `scope.only_member()`. The number is of who the person may write to now: a
/// customer still registered whose record they see, or who still takes part in this same deal.
fn select(scope: Scope, member: u8) -> String {
    let name = shown_name("c", "d.closed_on IS NOT NULL", scope);
    let sees = sees_contact("c", member);
    format!(
        "SELECT t.id, t.workspace_id, t.contact_id, t.deal_id, t.assignee_id, t.action, \
     t.due_on, t.due_time, t.completed_at, t.is_visit, t.property_id, t.note, \
     (SELECT {name} FROM customers.contacts c \
      LEFT JOIN customers.deals d ON d.workspace_id = t.workspace_id AND d.id = t.deal_id \
      WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id) AS contact_name, \
     (SELECT c.whatsapp FROM customers.contacts c WHERE c.workspace_id = t.workspace_id \
      AND c.id = t.contact_id AND c.deleted_at IS NULL AND c.transferred_at IS NULL \
      AND ({sees} OR EXISTS (SELECT 1 FROM customers.deal_parties p WHERE p.workspace_id = t.workspace_id \
      AND p.deal_id = t.deal_id AND p.contact_id = t.contact_id))) AS contact_whatsapp, \
     (SELECT d.property_title FROM customers.deals d \
      WHERE d.workspace_id = t.workspace_id AND d.id = t.deal_id) AS property_title, \
     (SELECT array_remove(ARRAY[c.owner_member_id, c.assignee_member_id], NULL) FROM customers.contacts c \
      WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id) AS contact_members, \
     (SELECT c.transferred_at IS NOT NULL FROM customers.contacts c \
      WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id) AS contact_has_left, \
     (SELECT c.deleted_at IS NOT NULL FROM customers.contacts c \
      WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id) AS contact_is_removed, \
     EXISTS (SELECT 1 FROM customers.deal_assignees a WHERE a.workspace_id = t.workspace_id \
      AND a.deal_id = t.deal_id AND a.user_id = t.assignee_id) AS assignee_is_in_deal"
    )
}

pub struct PostgresFollowUpRepository {
    pool: PgPool,
}

impl PostgresFollowUpRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct FollowUpRow {
    id: Uuid,
    workspace_id: Uuid,
    contact_id: Uuid,
    deal_id: Option<Uuid>,
    assignee_id: Option<Uuid>,
    action: String,
    due_on: Date,
    due_time: Option<Time>,
    completed_at: Option<OffsetDateTime>,
    is_visit: bool,
    property_id: Option<Uuid>,
    note: Option<String>,
    contact_name: String,
    contact_whatsapp: Option<String>,
    property_title: Option<String>,
    contact_members: Vec<Uuid>,
    contact_has_left: bool,
    contact_is_removed: bool,
    assignee_is_in_deal: bool,
}

impl From<FollowUpRow> for FollowUpRecord {
    fn from(row: FollowUpRow) -> Self {
        let data = FollowUpData {
            contact_id: row.contact_id,
            deal_id: row.deal_id,
            assignee_id: row.assignee_id,
            action: row.action,
            due_on: row.due_on,
            due_time: row.due_time,
            visit: row.is_visit.then_some(Visit {
                property_id: row.property_id,
                note: row.note,
            }),
        };
        Self {
            follow_up: FollowUp::restore(row.id, row.workspace_id, row.completed_at, data),
            contact_name: row.contact_name,
            contact_whatsapp: row.contact_whatsapp,
            property_title: row.property_title,
            contact_members: row.contact_members,
            contact_has_left: row.contact_has_left,
            contact_is_removed: row.contact_is_removed,
            assignee_is_in_deal: row.assignee_is_in_deal,
        }
    }
}

async fn find(
    conn: &mut PgConnection,
    scope: Scope,
    id: Uuid,
) -> Result<Option<FollowUpRecord>, UseCaseError> {
    let (select, visible) = (select(scope, 3), visible(3, 4));
    let row: Option<FollowUpRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{select} FROM customers.follow_ups t \
         WHERE t.workspace_id = $1 AND t.id = $2 AND t.deleted_at IS NULL AND {visible}"
    )))
    .bind(scope.workspace_id())
    .bind(id)
    .bind(scope.only_member())
    .bind(scope.only_user())
    .fetch_optional(conn)
    .await?;
    Ok(row.map(Into::into))
}

async fn require_party(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    data: &FollowUpData,
) -> Result<(), UseCaseError> {
    let Some(deal_id) = data.deal_id else {
        return Ok(());
    };
    let takes_part: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM customers.deal_parties \
         WHERE workspace_id = $1 AND deal_id = $2 AND contact_id = $3)",
    )
    .bind(workspace_id)
    .bind(deal_id)
    .bind(data.contact_id)
    .fetch_one(conn)
    .await?;
    if takes_part {
        return Ok(());
    }
    Err(UseCaseError::validation(
        "deal_id",
        "Este cliente não participa deste negócio.",
    ))
}

async fn require_seen_by(
    conn: &mut PgConnection,
    assignee: Option<Scope>,
    data: &FollowUpData,
) -> Result<(), UseCaseError> {
    let Some(assignee) = assignee else {
        return Ok(());
    };
    let contact_id = data.deal_id.is_none().then_some(data.contact_id);
    targets::hold(conn, assignee, contact_id, data.deal_id)
        .await
        .map_err(|error| match error {
            UseCaseError::Validation { .. } => assignee_without_access(data.deal_id),
            error => error,
        })
}

fn require_one(result: PgQueryResult) -> Result<(), UseCaseError> {
    if result.rows_affected() == 0 {
        return Err(UseCaseError::Conflict("follow_up".into()));
    }
    Ok(())
}

fn push_matching(query: &mut QueryBuilder<Postgres>, scope: Scope, filter: &FollowUpFilter) {
    query
        .push(" FROM customers.follow_ups t WHERE t.deleted_at IS NULL AND t.workspace_id = ")
        .push_bind(scope.workspace_id());
    match filter.period {
        None => {
            query.push(" AND t.completed_at IS NULL");
        }
        // One without words was of a customer who was erased.
        Some((from, to)) => {
            query
                .push(" AND t.action <> '' AND t.due_on BETWEEN ")
                .push_bind(from)
                .push(" AND ")
                .push_bind(to);
        }
    }
    push_sees_target(query, scope);
    if let Some(when) = filter.when {
        query
            .push(match when {
                FollowUpWhen::Late => " AND t.due_on < ",
                FollowUpWhen::Today => " AND t.due_on = ",
                FollowUpWhen::UntilToday => " AND t.due_on <= ",
                FollowUpWhen::Next => " AND t.due_on > ",
            })
            .push_bind(clock::business_date(filter.now));
    }
    match &filter.assignee {
        None => {}
        Some(FollowUpAssignee::User(user_id)) => {
            query.push(" AND t.assignee_id = ").push_bind(*user_id);
        }
        Some(FollowUpAssignee::NobodyOf { active, restricted }) => {
            let (users, members): (Vec<Uuid>, Vec<Uuid>) = restricted.iter().copied().unzip();
            query
                .push(" AND (t.assignee_id IS NULL OR t.assignee_id <> ALL (")
                .push_bind(active.clone())
                .push(") OR EXISTS (SELECT 1 FROM unnest(")
                .push_bind(users)
                .push("::uuid[], ")
                .push_bind(members)
                .push(
                    "::uuid[]) AS person (user_id, member_id) WHERE person.user_id = t.assignee_id \
                     AND NOT CASE WHEN t.deal_id IS NULL \
                     THEN EXISTS (SELECT 1 FROM customers.contacts c WHERE c.workspace_id = t.workspace_id \
                          AND c.id = t.contact_id AND (c.owner_member_id = person.member_id \
                          OR c.assignee_member_id = person.member_id)) \
                     ELSE EXISTS (SELECT 1 FROM customers.deal_assignees a WHERE a.workspace_id = t.workspace_id \
                          AND a.deal_id = t.deal_id AND a.user_id = person.user_id) END))",
                );
        }
    }
    if let Some(contact_id) = filter.contact_id {
        query.push(" AND t.contact_id = ").push_bind(contact_id);
    }
    if let Some(deal_id) = filter.deal_id {
        query.push(" AND t.deal_id = ").push_bind(deal_id);
    }
}

/// Each hour after `from` and up to `until` with an open follow-up or visit in charge of `actor`, which they may see now.
pub async fn appointment_hours(
    pool: &PgPool,
    actor: &Actor,
    from: OffsetDateTime,
    until: OffsetDateTime,
) -> Result<Vec<OffsetDateTime>, UseCaseError> {
    if actor.require("customer:read").is_err() {
        return Ok(Vec::new());
    }
    let scope = Scope::from(actor);
    let [from, until] = [from, until].map(clock::business_time);
    let written = |at: OffsetDateTime| PrimitiveDateTime::new(at.date(), at.time());
    let mut query = QueryBuilder::new(
        "SELECT DISTINCT t.due_on + t.due_time FROM customers.follow_ups t \
         WHERE t.completed_at IS NULL AND t.deleted_at IS NULL AND t.workspace_id = ",
    );
    query
        .push_bind(scope.workspace_id())
        .push(" AND t.assignee_id = ")
        .push_bind(actor.user_id())
        .push(" AND t.due_on BETWEEN ")
        .push_bind(from.date())
        .push(" AND ")
        .push_bind(until.date())
        .push(" AND t.due_on + t.due_time > ")
        .push_bind(written(from))
        .push(" AND t.due_on + t.due_time <= ")
        .push_bind(written(until));
    push_sees_target(&mut query, scope);
    let hours: Vec<PrimitiveDateTime> = query.build_query_scalar().fetch_all(pool).await?;
    let hours = hours.into_iter();
    Ok(hours
        .map(|hour| hour.assume_offset(from.offset()))
        .collect())
}

/// Of a follow-up or a visit, only this: no name, text or id leaves the database.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct DueToday {
    pub is_visit: bool,
    pub due_time: Option<Time>,
}

/// The open ones of today in the name of `actor` that they see now, by hour. None for who may not see customers.
pub async fn due_today(
    pool: &PgPool,
    actor: &Actor,
    now: OffsetDateTime,
) -> Result<Vec<DueToday>, UseCaseError> {
    if actor.require("customer:read").is_err() {
        return Ok(Vec::new());
    }
    let filter = FollowUpFilter {
        now,
        when: Some(FollowUpWhen::Today),
        period: None,
        assignee: Some(FollowUpAssignee::User(actor.user_id())),
        contact_id: None,
        deal_id: None,
    };
    let mut query = QueryBuilder::new("SELECT t.is_visit, t.due_time");
    push_matching(&mut query, Scope::from(actor), &filter);
    query.push(" ORDER BY t.due_time, t.id");
    Ok(query.build_query_as().fetch_all(pool).await?)
}

fn push_visits(
    query: &mut QueryBuilder<Postgres>,
    scope: Scope,
    property_id: Uuid,
    state: VisitState,
) {
    query
        .push(
            " FROM customers.follow_ups t WHERE t.is_visit AND t.deleted_at IS NULL \
             AND t.workspace_id = ",
        )
        .push_bind(scope.workspace_id())
        .push(" AND t.property_id = ")
        .push_bind(property_id)
        .push(match state {
            VisitState::Scheduled => " AND t.completed_at IS NULL",
            VisitState::Happened => {
                " AND EXISTS (SELECT 1 FROM customers.activities a WHERE a.workspace_id = t.workspace_id \
                 AND a.id = t.result_id AND a.kind = 'visit' AND a.deleted_at IS NULL)"
            }
        });
    push_sees_target(query, scope);
}

fn note(data: &FollowUpData) -> Option<&String> {
    data.visit.as_ref().and_then(|visit| visit.note.as_ref())
}

fn receiver(assignee: Option<Scope>) -> Option<Uuid> {
    assignee.and_then(|assignee| assignee.agency_member_id())
}

#[async_trait]
impl FollowUpRepository for PostgresFollowUpRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<FollowUpRecord>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        find(&mut conn, scope, id).await
    }

    async fn list(
        &self,
        scope: Scope,
        filter: &FollowUpFilter,
        page: PageRequest,
    ) -> Result<(Vec<FollowUpRecord>, u64), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let mut count = QueryBuilder::new("SELECT count(*)");
        push_matching(&mut count, scope, filter);
        let total: i64 = count.build_query_scalar().fetch_one(&mut *conn).await?;

        let mut arguments = PgArguments::default();
        arguments
            .add(scope.only_member())
            .map_err(sqlx::Error::Encode)?;
        let mut query = QueryBuilder::with_arguments(select(scope, 1), arguments);
        push_matching(&mut query, scope, filter);
        query
            .push(" ORDER BY t.due_on, t.due_time, t.id LIMIT ")
            .push_bind(page.limit())
            .push(" OFFSET ")
            .push_bind(page.offset());
        let rows: Vec<FollowUpRow> = query.build_query_as().fetch_all(&mut *conn).await?;
        let records = rows.into_iter().map(Into::into).collect();
        Ok((records, total.unsigned_abs()))
    }

    async fn list_visits(
        &self,
        scope: Scope,
        property_id: Uuid,
        state: VisitState,
        page: PageRequest,
    ) -> Result<Visits, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let mut count = QueryBuilder::new("SELECT count(*), count(DISTINCT t.contact_id)");
        push_visits(&mut count, scope, property_id, state);
        let (total, customers): (i64, i64) = count.build_query_as().fetch_one(&mut *conn).await?;

        let mut arguments = PgArguments::default();
        arguments
            .add(scope.only_member())
            .map_err(sqlx::Error::Encode)?;
        let mut query = QueryBuilder::with_arguments(select(scope, 1), arguments);
        push_visits(&mut query, scope, property_id, state);
        query
            .push(match state {
                VisitState::Scheduled => " ORDER BY t.due_on, t.due_time, t.id",
                VisitState::Happened => " ORDER BY t.due_on DESC, t.due_time DESC, t.id DESC",
            })
            .push(" LIMIT ")
            .push_bind(page.limit())
            .push(" OFFSET ")
            .push_bind(page.offset());
        let rows: Vec<FollowUpRow> = query.build_query_as().fetch_all(&mut *conn).await?;
        Ok(Visits {
            records: rows.into_iter().map(Into::into).collect(),
            total: total.unsigned_abs(),
            customers: customers.unsigned_abs(),
        })
    }

    async fn registered_by(
        &self,
        scope: Scope,
        attempt: Attempt,
    ) -> Result<Option<FollowUpRecord>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let first: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, action_user_id FROM customers.follow_ups \
             WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(scope.workspace_id())
        .bind(attempt.action_id)
        .fetch_optional(&mut *conn)
        .await?;
        let gone = || UseCaseError::NotFound("follow_up");
        match first {
            None => Ok(None),
            Some((_, user_id)) if user_id != attempt.user_id => Err(gone()),
            Some((id, _)) => Ok(Some(find(&mut conn, scope, id).await?.ok_or_else(gone)?)),
        }
    }

    async fn insert(
        &self,
        scope: Scope,
        assignee: Option<Scope>,
        follow_up: &FollowUp,
        attempt: Option<Attempt>,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError> {
        let (workspace_id, data) = (follow_up.workspace_id(), follow_up.data());
        let mut tx = membership::begin(&self.pool, scope, receiver(assignee).as_slice()).await?;
        targets::hold(&mut tx, scope, Some(data.contact_id), data.deal_id).await?;
        require_party(&mut tx, workspace_id, data).await?;
        require_seen_by(&mut tx, assignee, data).await?;
        let inserted = sqlx::query(
            "INSERT INTO customers.follow_ups (id, workspace_id, contact_id, deal_id, assignee_id, \
             action, due_on, due_time, action_id, action_user_id, is_visit, property_id, note, \
             created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, now(), now()) \
             ON CONFLICT (workspace_id, action_id) DO NOTHING",
        )
        .bind(follow_up.id())
        .bind(workspace_id)
        .bind(data.contact_id)
        .bind(data.deal_id)
        .bind(data.assignee_id)
        .bind(&data.action)
        .bind(data.due_on)
        .bind(data.due_time)
        .bind(attempt.map(|attempt| attempt.action_id))
        .bind(attempt.map(|attempt| attempt.user_id))
        .bind(data.visit.is_some())
        .bind(data.property_id())
        .bind(note(data))
        .execute(&mut *tx)
        .await?;
        if let Some(attempt) = attempt.filter(|_| inserted.rows_affected() == 0) {
            tx.rollback().await?;
            let first = self.registered_by(scope, attempt).await?;
            return first.ok_or(UseCaseError::NotFound("follow_up"));
        }
        outbox::publish(&mut tx, event).await?;
        let record = find(&mut tx, scope, follow_up.id())
            .await?
            .ok_or(UseCaseError::NotFound("follow_up"))?;
        tx.commit().await?;
        Ok(record)
    }

    async fn update(
        &self,
        scope: Scope,
        assignee: Option<Scope>,
        before: &FollowUp,
        after: &FollowUp,
        is_compared: bool,
        event: &OutboxEvent,
    ) -> Result<FollowUpRecord, UseCaseError> {
        let (workspace_id, old, new) = (after.workspace_id(), before.data(), after.data());
        let mut tx = membership::begin(&self.pool, scope, receiver(assignee).as_slice()).await?;
        if (old.contact_id, old.deal_id) != (new.contact_id, new.deal_id) {
            targets::hold(&mut tx, scope, Some(new.contact_id), new.deal_id).await?;
            require_party(&mut tx, workspace_id, new).await?;
        }
        if (old.contact_id, old.deal_id, old.assignee_id)
            != (new.contact_id, new.deal_id, new.assignee_id)
        {
            require_seen_by(&mut tx, assignee, new).await?;
        }
        let updated = sqlx::query(
            "UPDATE customers.follow_ups SET contact_id = $3, deal_id = $4, assignee_id = $5, \
             action = $6, due_on = $7, due_time = $8, property_id = $16, note = $17, updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND completed_at IS NULL AND deleted_at IS NULL \
             AND contact_id = $9 AND deal_id IS NOT DISTINCT FROM $10 AND assignee_id IS NOT DISTINCT FROM $11 \
             AND (NOT $12 OR (action = $13 AND due_on = $14 AND due_time IS NOT DISTINCT FROM $15 \
             AND property_id IS NOT DISTINCT FROM $18 AND note IS NOT DISTINCT FROM $19))",
        )
        .bind(workspace_id)
        .bind(after.id())
        .bind(new.contact_id)
        .bind(new.deal_id)
        .bind(new.assignee_id)
        .bind(&new.action)
        .bind(new.due_on)
        .bind(new.due_time)
        .bind(old.contact_id)
        .bind(old.deal_id)
        .bind(old.assignee_id)
        .bind(is_compared)
        .bind(&old.action)
        .bind(old.due_on)
        .bind(old.due_time)
        .bind(new.property_id())
        .bind(note(new))
        .bind(old.property_id())
        .bind(note(old))
        .execute(&mut *tx)
        .await?;
        if is_compared && updated.rows_affected() == 0 {
            return Err(changed_elsewhere());
        }
        require_one(updated)?;
        outbox::publish(&mut tx, event).await?;
        let record = find(&mut tx, scope, after.id())
            .await?
            .ok_or(UseCaseError::NotFound("follow_up"))?;
        tx.commit().await?;
        Ok(record)
    }

    async fn complete(
        &self,
        scope: Scope,
        completed: &FollowUp,
        result: Option<&Activity>,
        events: &[OutboxEvent],
    ) -> Result<(), UseCaseError> {
        let (workspace_id, data) = (completed.workspace_id(), completed.data());
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        if result.is_some() {
            let contact_id = data.deal_id.is_none().then_some(data.contact_id);
            targets::hold(
                &mut tx,
                Scope::everything_in(workspace_id),
                contact_id,
                data.deal_id,
            )
            .await
            .map_err(|error| match error {
                UseCaseError::Validation { .. } => UseCaseError::Conflict("follow_up".into()),
                error => error,
            })?;
        }
        // The result of a visit says its place, day and hour: they are still the ones that were read.
        let updated = sqlx::query(
            "UPDATE customers.follow_ups SET completed_at = $3, updated_at = $3, result_id = $9 \
             WHERE workspace_id = $1 AND id = $2 AND completed_at IS NULL AND deleted_at IS NULL \
             AND (NOT is_visit OR (action = $4 AND due_on = $5 AND due_time IS NOT DISTINCT FROM $6 \
             AND contact_id = $7 AND deal_id IS NOT DISTINCT FROM $8))",
        )
        .bind(workspace_id)
        .bind(completed.id())
        .bind(completed.completed_at())
        .bind(&data.action)
        .bind(data.due_on)
        .bind(data.due_time)
        .bind(data.contact_id)
        .bind(data.deal_id)
        .bind(result.map(Activity::id))
        .execute(&mut *tx)
        .await?;
        require_one(updated)?;
        if let Some(result) = result {
            activities::insert(&mut tx, result).await?;
            hold_facts::activity_changed(&mut tx, scope.agency_member_id(), None, Some(result))
                .await?;
        }
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    async fn remove(
        &self,
        scope: Scope,
        follow_up: &FollowUp,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let removed = sqlx::query(
            "UPDATE customers.follow_ups SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND completed_at IS NULL AND deleted_at IS NULL",
        )
        .bind(follow_up.workspace_id())
        .bind(follow_up.id())
        .execute(&mut *tx)
        .await?;
        require_one(removed)?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
