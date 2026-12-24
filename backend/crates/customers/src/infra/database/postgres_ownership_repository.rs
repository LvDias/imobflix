#[cfg(test)]
mod tests;

use async_trait::async_trait;
use shared_kernel::{Encryption, OutboxEvent, PageRequest, UseCaseError, clock, outbox};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::membership;
use super::owner_notices::{self, Notice};
use super::ownership_requests::{Cancelled, add_history, cancel_open};
use super::{contacts, data_facts, stored};
use crate::application::repositories::traits::{
    AssignmentOfContactAudit, OwnershipRepository, OwnershipReview,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{Contact, DataBlock, HistoryChange, OwnerNoticeKind};

const ALREADY_ATTENDED: &str = "Esta pessoa já atende outro cadastro com este documento. Una os dois cadastros antes de trocar o responsável.";

/// $1 is the workspace; $2, the member who brought them, or null for all.
pub(super) const TO_REVIEW: &str = "FROM customers.contacts c LEFT JOIN LATERAL ( \
     SELECT o.id FROM customers.contacts o WHERE o.workspace_id = c.workspace_id AND o.ownership = 'agency' \
     AND o.deleted_at IS NULL AND o.transferred_at IS NULL AND o.created_at < c.created_at \
     AND (o.whatsapp = c.whatsapp OR o.document = c.document) ORDER BY o.created_at, o.id LIMIT 1 \
     ) older ON true \
     WHERE c.workspace_id = $1 AND ($2::uuid IS NULL OR c.owner_member_id = $2) \
     AND c.ownership = 'broker' AND c.deleted_at IS NULL AND c.transferred_at IS NULL \
     AND (c.ownership_reviewed_at IS NULL OR (older.id IS NOT NULL AND NOT c.ownership_reviewed_as_repeated))";

pub struct PostgresOwnershipRepository {
    pool: PgPool,
    encryption: Encryption,
}

impl PostgresOwnershipRepository {
    pub fn new(pool: PgPool, encryption: Encryption) -> Self {
        Self { pool, encryption }
    }
}

fn member_of(scope: Scope) -> Result<Uuid, UseCaseError> {
    scope.agency_member_id().ok_or(UseCaseError::Forbidden)
}

#[async_trait]
impl OwnershipRepository for PostgresOwnershipRepository {
    async fn find(&self, scope: Scope, id: Uuid) -> Result<Option<Contact>, UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        contacts::find(&mut conn, &self.encryption, scope, id).await
    }

    async fn assign(
        &self,
        scope: Scope,
        contact: &Contact,
        member_id: Option<Uuid>,
        audit: AssignmentOfContactAudit<'_>,
    ) -> Result<i64, UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, member_id.as_slice()).await?;
        let before: Option<Option<Uuid>> = sqlx::query_scalar(
            "UPDATE customers.contacts c SET assignee_member_id = $4, version = c.version + 1, updated_at = now() \
             FROM (SELECT id, assignee_member_id FROM customers.contacts \
                   WHERE workspace_id = $1 AND id = $2 FOR UPDATE) before \
             WHERE c.workspace_id = $1 AND c.id = before.id AND c.version = $3 AND c.deleted_at IS NULL \
             AND c.transferred_at IS NULL AND c.ownership IS NOT NULL RETURNING before.assignee_member_id",
        )
        .bind(scope.workspace_id())
        .bind(contact.id())
        .bind(contact.version())
        .bind(member_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|error| match contacts::document_taken(error) {
            UseCaseError::Validation { .. } => UseCaseError::Refused(ALREADY_ATTENDED.into()),
            error => error,
        })?;
        let before = before.ok_or_else(|| UseCaseError::Conflict("contact".into()))?;
        if before == member_id {
            tx.rollback().await?;
            return Ok(contact.version());
        }
        let workspace_id = scope.workspace_id();
        let (id, kind) = (contact.id(), OwnerNoticeKind::ContactAssigned);
        let notice = Notice::default();
        if owner_notices::tell_owner(&mut tx, scope, id, kind, notice, clock::now()).await? {
            let change = HistoryChange::ContactAssigned { contact_id: id };
            add_history(&mut tx, workspace_id, scope.author_id(), change).await?;
        }
        let which = Cancelled::OnlyToBroker;
        let audit = cancel_open(&mut tx, scope, contact.id(), which, audit(before)?).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(contact.version() + 1)
    }

    async fn with_kept_value(
        &self,
        scope: Scope,
        contact: &Contact,
        block: DataBlock,
    ) -> Result<Option<Contact>, UseCaseError> {
        let Some(member_id) = scope.agency_member_id() else {
            return Ok(None);
        };
        let mut conn = self.pool.acquire().await?;
        let kept =
            data_facts::find_kept(&mut conn, &self.encryption, contact, block, member_id).await?;
        let Some(value) = kept else {
            return Ok(None);
        };
        let mut data = contact.data().clone();
        stored(
            "contact_data_facts.kept_value",
            block.put_in(&mut data, &value),
        )?;
        contact.updated(data, clock::now()).map(Some)
    }

    async fn restore(
        &self,
        scope: Scope,
        before: &Contact,
        after: &Contact,
        block: DataBlock,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let member_id = member_of(scope)?;
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        contacts::update(&mut tx, &self.encryption, scope, before, after).await?;
        data_facts::record(&mut tx, after, block, member_id, clock::now()).await?;
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_reviews(
        &self,
        scope: Scope,
        owner_member_id: Option<Uuid>,
        page: PageRequest,
    ) -> Result<(Vec<OwnershipReview>, u64), UseCaseError> {
        let mut conn = self.pool.acquire().await?;
        let total: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) {TO_REVIEW}")))
                .bind(scope.workspace_id())
                .bind(owner_member_id)
                .fetch_one(&mut *conn)
                .await?;
        let rows: Vec<(Uuid, String, Uuid, OffsetDateTime, Option<Uuid>)> =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "SELECT c.id, c.name, c.owner_member_id, c.created_at, older.id {TO_REVIEW} \
                 ORDER BY c.created_at DESC, c.id DESC LIMIT $3 OFFSET $4"
            )))
            .bind(scope.workspace_id())
            .bind(owner_member_id)
            .bind(page.limit())
            .bind(page.offset())
            .fetch_all(conn.as_mut())
            .await?;
        let reviews = rows
            .into_iter()
            .map(
                |(contact_id, name, owner_member_id, registered_at, older_contact_id)| {
                    OwnershipReview {
                        contact_id,
                        name,
                        owner_member_id,
                        registered_at,
                        older_contact_id,
                    }
                },
            )
            .collect();
        Ok((reviews, total as u64))
    }

    async fn review(
        &self,
        scope: Scope,
        id: Uuid,
        as_repeated: bool,
        audit: OutboxEvent,
    ) -> Result<(), UseCaseError> {
        let mut tx = membership::begin(&self.pool, scope, &[]).await?;
        let reviewed = sqlx::query(
            "UPDATE customers.contacts SET ownership_reviewed_at = now(), ownership_reviewed_as_repeated = $3 \
             WHERE workspace_id = $1 AND id = $2 AND ownership = 'broker' AND deleted_at IS NULL \
             AND transferred_at IS NULL",
        )
        .bind(scope.workspace_id())
        .bind(id)
        .bind(as_repeated)
        .execute(&mut *tx)
        .await?;
        if reviewed.rows_affected() == 0 {
            return Err(UseCaseError::NotFound("contact"));
        }
        outbox::publish(&mut tx, &audit).await?;
        tx.commit().await?;
        Ok(())
    }
}
