use async_trait::async_trait;
use shared_kernel::{OutboxEvent, PageRequest, UseCaseError, outbox};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::activities::{self, ActivityRow, COLUMNS};
use super::hold_facts;
use super::membership;
use super::postgres_deal_query::IS_OPEN;
use super::referrals::HISTORY_KINDS;
use super::scope::{names_who_left, sees_contact, sees_deal, shown_name};
use super::targets::{self, visible};
use crate::application::attempt::Attempt;
use crate::application::repositories::traits::{
    ActivityRepository, ProposalAnswer, TimelineFilter, TimelineItem,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Activity, ActivityContent, ActivityTarget};
use crate::enterprise::value_objects::{ProposalStatus, RecordKind};

pub struct PostgresActivityRepository {
    pool: PgPool,
}

impl PostgresActivityRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct TimelineRow {
    #[sqlx(flatten)]
    activity: ActivityRow,
    contact_name: Option<String>,
    property_title: Option<String>,
}

async fn has_counter_offer(
    conn: &mut PgConnection,
    proposal: &Activity,
) -> Result<bool, UseCaseError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT FROM customers.activities WHERE workspace_id = $1 AND deal_id = $2 \
         AND kind = 'proposal' AND deleted_at IS NULL AND details -> 'proposal' ->> 'answers_id' = $3::uuid::text)",
    )
    .bind(proposal.workspace_id())
    .bind(proposal.deal_id())
    .bind(proposal.id())
    .fetch_one(conn)
    .await?)
}

impl TryFrom<TimelineRow> for TimelineItem {
    type Error = UseCaseError;

    fn try_from(row: TimelineRow) -> Result<Self, UseCaseError> {
        Ok(Self {
            activity: row.activity.try_into()?,
            contact_name: row.contact_name,
            property_title: row.property_title,
        })
    }
}

fn record_kinds() -> Vec<&'static str> {
    RecordKind::ALL.iter().map(|kind| kind.as_str()).collect()
}

#[async_trait]
impl ActivityRepository for PostgresActivityRepository {
    async fn find_record(&self, scope: Scope, id: Uuid) -> Result<Option<Activity>, UseCaseError> {
        let workspace_id = scope.workspace_id();
        let visible = visible(4, 5);
        sqlx::query_as::<_, ActivityRow>(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM customers.activities t \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL AND kind = ANY ($3) AND {visible}"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(record_kinds())
        .bind(scope.only_member())
        .bind(scope.only_user())
        .fetch_optional(&self.pool)
        .await?
        .map(TryInto::try_into)
        .transpose()
    }

    async fn timeline(
        &self,
        scope: Scope,
        target: ActivityTarget,
        filter: Option<TimelineFilter>,
        with_referrals: bool,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError> {
        let workspace_id = scope.workspace_id();
        let (table, entity, sees, about, id) = match target {
            ActivityTarget::Contact(id) => (
                "contacts",
                "contact",
                sees_contact("e", 3),
                "(contact_id = $2 OR deal_id = ANY (ARRAY(SELECT p.deal_id FROM customers.deal_parties p \
                 WHERE p.workspace_id = $1 AND p.contact_id = $2)))",
                id,
            ),
            ActivityTarget::Deal(id) => ("deals", "deal", sees_deal("e", 3), "deal_id = $2", id),
        };
        let viewer = match target {
            ActivityTarget::Contact(_) => scope.only_member(),
            ActivityTarget::Deal(_) => scope.only_user(),
        };
        let mut conn = self.pool.acquire().await?;
        let exists: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT EXISTS (SELECT 1 FROM customers.{table} e \
             WHERE e.workspace_id = $1 AND e.id = $2 AND e.deleted_at IS NULL AND {sees})"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(viewer)
        .fetch_one(&mut *conn)
        .await?;
        if !exists {
            return Err(UseCaseError::NotFound(entity));
        }

        let visible = visible(5, 6);
        let name = shown_name("c", "d.closed_on IS NOT NULL", scope);
        let is_named = names_who_left("d.closed_on IS NOT NULL", scope);
        // What the person wrote in the form of the site is theirs, as the name is.
        let columns = COLUMNS.replace(
            " body,",
            &format!(
                " CASE WHEN kind = 'site_form' AND EXISTS (SELECT 1 FROM customers.contacts c \
                 LEFT JOIN customers.deals d ON d.workspace_id = t.workspace_id AND d.id = t.deal_id \
                 WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id \
                 AND c.transferred_at IS NOT NULL AND NOT {is_named}) THEN NULL ELSE body END AS body,"
            ),
        );
        let only_proposals = filter == Some(TimelineFilter::Proposals);
        let matching = format!(
            "FROM customers.activities t WHERE workspace_id = $1 AND deleted_at IS NULL AND {about} \
             AND ($3::boolean IS NULL OR (kind = ANY ($4)) = $3) AND {visible} \
             AND ($7 OR kind NOT IN {HISTORY_KINDS}){}",
            if only_proposals {
                " AND kind = 'proposal' AND details -> 'proposal' IS NOT NULL"
            } else {
                ""
            }
        );
        // With more proposals than one page, the accepted one is still seen.
        let accepted_first = if only_proposals {
            "details -> 'proposal' ->> 'status' = 'accepted' DESC, "
        } else {
            ""
        };
        let only_records = filter.map(|filter| filter != TimelineFilter::History);
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {matching}")))
                .bind(workspace_id)
                .bind(id)
                .bind(only_records)
                .bind(record_kinds())
                .bind(scope.only_member())
                .bind(scope.only_user())
                .bind(with_referrals)
                .fetch_one(&mut *conn)
                .await?;
        let rows: Vec<TimelineRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {columns}, \
             (SELECT {name} FROM customers.contacts c \
              LEFT JOIN customers.deals d ON d.workspace_id = t.workspace_id AND d.id = t.deal_id \
              WHERE c.workspace_id = t.workspace_id AND c.id = t.contact_id) AS contact_name, \
             (SELECT d.property_title FROM customers.deals d \
              WHERE d.workspace_id = t.workspace_id AND d.id = t.deal_id) AS property_title \
             {matching} ORDER BY {accepted_first}occurred_at DESC, id DESC LIMIT $8 OFFSET $9"
        )))
        .bind(workspace_id)
        .bind(id)
        .bind(only_records)
        .bind(record_kinds())
        .bind(scope.only_member())
        .bind(scope.only_user())
        .bind(with_referrals)
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let items = rows
            .into_iter()
            .map(TimelineItem::try_from)
            .collect::<Result<_, UseCaseError>>()?;
        Ok((items, total.unsigned_abs()))
    }

    async fn open_proposals(
        &self,
        scope: Scope,
        today: Date,
        page: PageRequest,
    ) -> Result<(Vec<TimelineItem>, u64), UseCaseError> {
        let sees = sees_deal("d", 2);
        let name = shown_name("c", "false", scope);
        // Nobody answers a proposal of a deal whose people were all erased.
        let matching = format!(
            "FROM customers.activities t WHERE t.workspace_id = $1 AND t.kind = 'proposal' AND t.deleted_at IS NULL \
             AND t.details -> 'proposal' ->> 'status' = 'open' \
             AND EXISTS (SELECT 1 FROM customers.deals d WHERE d.workspace_id = t.workspace_id \
             AND d.id = t.deal_id AND d.deleted_at IS NULL AND {IS_OPEN} AND {sees}) \
             AND EXISTS (SELECT 1 FROM customers.deal_parties p \
             JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
             WHERE p.workspace_id = t.workspace_id AND p.deal_id = t.deal_id AND c.anonymized_at IS NULL)"
        );
        let mut conn = self.pool.acquire().await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {matching}")))
                .bind(scope.workspace_id())
                .bind(scope.only_user())
                .fetch_one(&mut *conn)
                .await?;
        // Compared as the text of the JSON: YYYY-MM-DD.
        let valid_until = "(t.details -> 'proposal' ->> 'valid_until')";
        let rows: Vec<TimelineRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {COLUMNS}, \
             (SELECT {name} FROM customers.deal_parties p \
              JOIN customers.contacts c ON c.workspace_id = p.workspace_id AND c.id = p.contact_id \
              WHERE p.workspace_id = t.workspace_id AND p.deal_id = t.deal_id \
              ORDER BY CASE p.role WHEN 'buyer' THEN 0 WHEN 'seller' THEN 1 ELSE 2 END, p.position LIMIT 1) \
              AS contact_name, \
             (SELECT d.property_title FROM customers.deals d \
              WHERE d.workspace_id = t.workspace_id AND d.id = t.deal_id) AS property_title \
             {matching} \
             ORDER BY {valid_until} IS NULL, {valid_until} < $3, \
             CASE WHEN {valid_until} >= $3 THEN {valid_until} END, \
             {valid_until} DESC, t.occurred_at DESC, t.id DESC LIMIT $4 OFFSET $5"
        )))
        .bind(scope.workspace_id())
        .bind(scope.only_user())
        .bind(today.to_string())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(&mut *conn)
        .await?;
        let items = rows
            .into_iter()
            .map(TimelineItem::try_from)
            .collect::<Result<_, UseCaseError>>()?;
        Ok((items, total.unsigned_abs()))
    }

    async fn registered_by(
        &self,
        scope: Scope,
        attempt: Attempt,
    ) -> Result<Option<Activity>, UseCaseError> {
        let first: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, action_user_id FROM customers.activities \
             WHERE workspace_id = $1 AND action_id = $2",
        )
        .bind(scope.workspace_id())
        .bind(attempt.action_id)
        .fetch_optional(&self.pool)
        .await?;
        let gone = || UseCaseError::NotFound("activity");
        match first {
            None => Ok(None),
            Some((_, user_id)) if user_id != attempt.user_id => Err(gone()),
            Some((id, _)) => Ok(Some(self.find_record(scope, id).await?.ok_or_else(gone)?)),
        }
    }

    async fn insert(
        &self,
        scope: Scope,
        activity: &Activity,
        attempt: Option<Attempt>,
        event: &OutboxEvent,
    ) -> Result<Activity, UseCaseError> {
        let contact_id = match activity.data().content {
            ActivityContent::Record {
                target: ActivityTarget::Contact(id),
                ..
            } => Some(id),
            _ => None,
        };
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        targets::hold(&mut tx, scope, contact_id, activity.deal_id()).await?;
        let is_inserted = activities::insert_once(&mut tx, activity, attempt).await?;
        if let Some(attempt) = attempt.filter(|_| !is_inserted) {
            tx.rollback().await?;
            let first = self.registered_by(scope, attempt).await?;
            return first.ok_or(UseCaseError::NotFound("activity"));
        }
        hold_facts::activity_changed(&mut tx, scope.agency_member_id(), None, Some(activity))
            .await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(activity.clone())
    }

    async fn update(
        &self,
        scope: Scope,
        author_member_id: Option<Uuid>,
        before: &Activity,
        after: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        activities::update(&mut tx, before, after).await?;
        hold_facts::activity_changed(&mut tx, author_member_id, Some(before), Some(after)).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn has_answered(
        &self,
        scope: Scope,
        attempt: Attempt,
        proposal_id: Uuid,
    ) -> Result<bool, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.activities WHERE workspace_id = $1 AND action_id = $2 \
             AND action_user_id = $3 AND kind = 'proposal_answered' \
             AND details -> 'proposal_answer' ->> 'proposal_id' = $4::uuid::text)",
        )
        .bind(scope.workspace_id())
        .bind(attempt.action_id)
        .bind(attempt.user_id)
        .bind(proposal_id)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn answer(
        &self,
        scope: Scope,
        ProposalAnswer {
            before,
            after,
            entry,
        }: ProposalAnswer<'_>,
        attempt: Option<Attempt>,
        events: &[OutboxEvent],
    ) -> Result<bool, UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        targets::hold(&mut tx, scope, None, before.deal_id()).await?;
        if !activities::insert_once(&mut tx, entry, attempt).await? {
            return Ok(false);
        }
        activities::update(&mut tx, before, after).await?;
        let was_countered = before
            .proposal()
            .is_some_and(|proposal| proposal.status == ProposalStatus::Countered);
        if was_countered && has_counter_offer(&mut tx, before).await? {
            return Err(UseCaseError::Refused(
                "Esta proposta teve uma contraproposta. Remova a contraproposta antes.".into(),
            ));
        }
        hold_facts::activity_changed(&mut tx, scope.agency_member_id(), None, Some(entry)).await?;
        for event in events {
            outbox::publish(&mut tx, event).await?;
        }
        tx.commit().await?;
        Ok(true)
    }

    async fn remove(
        &self,
        scope: Scope,
        author_member_id: Option<Uuid>,
        activity: &Activity,
        event: &OutboxEvent,
    ) -> Result<(), UseCaseError> {
        // Somebody may answer a proposal between its reading and this.
        let version = activity.proposal().map(|_| activity.version());
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let removed = sqlx::query(
            "UPDATE customers.activities SET deleted_at = now(), updated_at = now() \
             WHERE workspace_id = $1 AND id = $2 AND deleted_at IS NULL \
             AND ($3::bigint IS NULL OR version = $3)",
        )
        .bind(activity.workspace_id())
        .bind(activity.id())
        .bind(version)
        .execute(&mut *tx)
        .await?;
        if removed.rows_affected() == 0 {
            return Err(match version {
                Some(_) => UseCaseError::Conflict("activity".into()),
                None => UseCaseError::NotFound("activity"),
            });
        }
        hold_facts::activity_changed(&mut tx, author_member_id, Some(activity), None).await?;
        outbox::publish(&mut tx, event).await?;
        tx.commit().await?;
        Ok(())
    }
}
