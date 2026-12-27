use async_trait::async_trait;
use shared_kernel::{Encryption, PageRequest, UseCaseError, clock};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::contacts::STILL_STORED;
use super::owner_notices::readable;
use super::postgres_departure_record_repository::count_deals_to_answer;
use super::scope::{sees_contact, sees_deal};
use super::stored;
use crate::application::repositories::traits::{
    NoticeReader, OwnerNoticeRepository, WaitingInDepartures,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{NoticeAbout, OwnerNotice, OwnerNoticeKind};

const ERASED_AT_ONCE: i64 = 1_000;

pub struct PostgresOwnerNoticeRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresOwnerNoticeRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

#[derive(sqlx::FromRow)]
struct NoticeRow {
    id: Uuid,
    contact_id: Option<Uuid>,
    property_id: Option<Uuid>,
    deal_id: Option<Uuid>,
    kind: String,
    actor_member_id: Option<Uuid>,
    fields: Vec<String>,
    left_deal: bool,
    previous_value: Option<Vec<u8>>,
    occurred_at: OffsetDateTime,
    is_seen: bool,
    waits_in_departures: bool,
    contact_name: Option<String>,
    is_contact_removed: Option<bool>,
    sees_deal: Option<bool>,
    property_title: Option<String>,
}

impl NoticeRow {
    fn into_notice(self, encryption: &Encryption) -> Result<OwnerNotice, UseCaseError> {
        let is_deal_hidden = self.deal_id.is_some() && self.sees_deal != Some(true);
        let property = self.property_id.map(|id| (id, self.fields.clone()));
        let about = match self.contact_id.zip(self.contact_name) {
            Some((contact_id, contact_name)) => Some(NoticeAbout {
                contact_id,
                contact_name,
                is_contact_removed: self.is_contact_removed == Some(true),
                deal: self
                    .deal_id
                    .filter(|_| !is_deal_hidden)
                    .map(|id| (id, self.property_title)),
                fields: if is_deal_hidden {
                    Vec::new()
                } else {
                    self.fields
                },
                previous: self
                    .previous_value
                    .map(|value| readable(encryption, self.id, &value))
                    .transpose()?,
            }),
            None => None,
        };
        Ok(OwnerNotice {
            id: self.id,
            kind: stored("owner_notices.kind", OwnerNoticeKind::parse(&self.kind))?,
            actor_member_id: self.actor_member_id,
            left_deal: self.left_deal,
            occurred_at: self.occurred_at,
            is_seen: self.is_seen,
            waits_in_departures: self.waits_in_departures,
            about,
            property,
        })
    }
}

#[async_trait]
impl OwnerNoticeRepository for PostgresOwnerNoticeRepository {
    async fn list(
        &self,
        scope: Scope,
        only_unseen: bool,
        page: PageRequest,
    ) -> Result<(Vec<OwnerNotice>, u64), UseCaseError> {
        let member_id = scope.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        let mut conn = self.pool.acquire().await?;
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM customers.owner_notices \
             WHERE workspace_id = $1 AND member_id = $2 AND (NOT $3 OR seen_at IS NULL)",
        )
        .bind(scope.workspace_id())
        .bind(member_id)
        .bind(only_unseen)
        .fetch_one(&mut *conn)
        .await?;
        let (contact, deal) = (sees_contact("c", 4), sees_deal("d", 5));
        let rows: Vec<NoticeRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT n.id, n.contact_id, n.property_id, n.deal_id, n.kind, n.actor_member_id, n.fields, \
             coalesce($6 = ANY (n.removed_user_ids), false) AS left_deal, n.previous_value, \
             n.occurred_at, n.seen_at IS NOT NULL AS is_seen, c.name AS contact_name, \
             c.deleted_at IS NOT NULL AS is_contact_removed, \
             n.kind = 'erasure_items' AND EXISTS (SELECT FROM customers.departure_contacts l \
             WHERE l.workspace_id = n.workspace_id AND l.contact_id = n.contact_id \
             AND l.items_told_on IS NOT NULL) AS waits_in_departures, \
             {deal} AS sees_deal, d.property_title \
             FROM (SELECT * FROM customers.owner_notices \
                   WHERE workspace_id = $1 AND member_id = $2 AND (NOT $3 OR seen_at IS NULL) \
                   ORDER BY occurred_at DESC, id DESC LIMIT $7 OFFSET $8) n \
             LEFT JOIN customers.contacts c ON c.workspace_id = n.workspace_id AND c.id = n.contact_id \
             AND {STILL_STORED} AND {contact} \
             LEFT JOIN customers.deals d ON d.workspace_id = n.workspace_id AND d.id = n.deal_id \
             AND d.deleted_at IS NULL \
             ORDER BY n.occurred_at DESC, n.id DESC"
        )))
        .bind(scope.workspace_id())
        .bind(member_id)
        .bind(only_unseen)
        .bind(scope.only_member())
        .bind(scope.only_user())
        .bind(scope.author_id())
        .bind(page.limit())
        .bind(page.offset())
        .fetch_all(conn.as_mut())
        .await?;
        let notices = rows
            .into_iter()
            .map(|row| row.into_notice(&self.encryption))
            .collect::<Result<_, _>>()?;
        Ok((notices, total as u64))
    }

    async fn count_in_departures(
        &self,
        workspace_id: Uuid,
    ) -> Result<WaitingInDepartures, UseCaseError> {
        let (customer_requests, erasures_to_confirm): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM customers.broker_requests WHERE workspace_id = $1 \
             AND answer IS NULL AND customer_name IS NOT NULL), \
             (SELECT count(*) FROM customers.departure_contacts WHERE workspace_id = $1 \
             AND items_told_on IS NOT NULL)",
        )
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await?;
        let deals_to_answer = count_deals_to_answer(&self.pool, workspace_id).await?;
        Ok(WaitingInDepartures {
            customer_requests: customer_requests as u64,
            erasures_to_confirm: erasures_to_confirm as u64,
            deals_to_answer: deals_to_answer as u64,
        })
    }

    async fn mark_seen(&self, scope: Scope, ids: &[Uuid]) -> Result<(), UseCaseError> {
        let member_id = scope.agency_member_id().ok_or(UseCaseError::Forbidden)?;
        sqlx::query(
            "UPDATE customers.owner_notices SET seen_at = $4 WHERE workspace_id = $1 \
             AND member_id = $2 AND id = ANY ($3) AND seen_at IS NULL",
        )
        .bind(scope.workspace_id())
        .bind(member_id)
        .bind(ids)
        .bind(clock::now())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn waiting_for_email(&self) -> Result<Vec<NoticeReader>, UseCaseError> {
        let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT workspace_id, member_id FROM customers.owner_notices n \
             WHERE seen_at IS NULL AND emailed_on IS NULL AND NOT EXISTS (SELECT FROM customers.departures d WHERE d.workspace_id = n.workspace_id \
             AND d.member_id = n.member_id) ORDER BY workspace_id, member_id",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(workspace_id, member_id)| NoticeReader {
                workspace_id,
                member_id,
            })
            .collect())
    }

    async fn claim_email(
        &self,
        reader: NoticeReader,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<Option<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "INSERT INTO customers.owner_notice_emails AS email \
             (id, workspace_id, member_id, day, attempts, next_attempt_at) \
             VALUES ($1, $2, $3, $4, 1, $5 + interval '5 minutes') \
             ON CONFLICT (workspace_id, member_id, day) DO UPDATE \
             SET attempts = email.attempts + 1, next_attempt_at = $5 + \
             least(interval '5 minutes' * power(2, least(email.attempts, 4)), interval '1 hour') \
             WHERE email.sent_at IS NULL AND email.next_attempt_at <= $5 RETURNING id",
        )
        .bind(Uuid::now_v7())
        .bind(reader.workspace_id)
        .bind(reader.member_id)
        .bind(day)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?)
    }

    async fn email_sent(
        &self,
        reader: NoticeReader,
        id: Uuid,
        day: Date,
        now: OffsetDateTime,
    ) -> Result<(), UseCaseError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "UPDATE customers.owner_notice_emails SET sent_at = $3 WHERE workspace_id = $1 AND id = $2",
        )
        .bind(reader.workspace_id)
        .bind(id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE customers.owner_notices SET emailed_on = $3 WHERE workspace_id = $1 \
             AND member_id = $2 AND emailed_on IS NULL AND occurred_at <= $4",
        )
        .bind(reader.workspace_id)
        .bind(reader.member_id)
        .bind(day)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn clear_emails(&self, before: Date) -> Result<(), UseCaseError> {
        sqlx::query("DELETE FROM customers.owner_notice_emails WHERE day < $1")
            .bind(before)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    async fn erase_previous_before(&self, limit: OffsetDateTime) -> Result<u64, UseCaseError> {
        let erased = sqlx::query(
            "UPDATE customers.owner_notices SET previous_value = NULL WHERE id IN ( \
             SELECT id FROM customers.owner_notices WHERE previous_value IS NOT NULL AND occurred_at < $1 \
             LIMIT $2 FOR UPDATE SKIP LOCKED)",
        )
        .bind(limit)
        .bind(ERASED_AT_ONCE)
        .execute(&self.pool)
        .await?;
        Ok(erased.rows_affected())
    }

    async fn delete_seen_before(&self, limit: OffsetDateTime) -> Result<u64, UseCaseError> {
        let deleted = sqlx::query(
            "DELETE FROM customers.owner_notices WHERE id IN ( \
             SELECT id FROM customers.owner_notices WHERE seen_at < $1 LIMIT $2 FOR UPDATE SKIP LOCKED)",
        )
        .bind(limit)
        .bind(ERASED_AT_ONCE)
        .execute(&self.pool)
        .await?;
        Ok(deleted.rows_affected())
    }
}

#[cfg(test)]
mod tests;
