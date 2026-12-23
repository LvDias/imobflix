#[cfg(test)]
mod tests;

use async_trait::async_trait;
use shared_kernel::{UseCaseError, clock, outbox};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use uuid::Uuid;

use super::erasure::{erase, erase_block, erase_file, last_closing, lock_deals};
use super::owner_notices::tell_member;
use super::ownership_requests::{Cancelled, cancel_open};
use super::stored;
use crate::application::repositories::traits::{
    Erased, ErasureAnswer, ErasureChange, ErasureRequestAudit, ErasureRequestRepository,
    ExportedErasureRequest, NewErasureRequest, OpenErasure, SettledAudit, SettledErasure,
};
use crate::application::scope::Scope;
use crate::enterprise::entities::{
    AgencyMember, DataBlock, ErasureStatus, ErasureStep, ErasureTarget, ErasureTerms,
    OwnerNoticeKind,
};
use crate::enterprise::value_objects::retention;

const NOT_NEEDED: &str = "Este apagamento não precisa de pedido. Faça direto na ficha.";
const ALREADY_OPEN: &str = "Já existe um pedido aberto para apagar isto.";
const NEEDS_THE_DOCUMENT: &str =
    "O pedido anterior caiu sem o documento. Anexe o pedido escrito da pessoa para pedir de novo.";
const NO_LONGER_OPEN: &str = "Este pedido não vale mais.";
const TOO_LATE_TO_CONTEST: &str = "O prazo para contestar terminou.";
const ALREADY_CONTESTED: &str = "Você já contestou este pedido.";
const ALREADY_ATTACHED: &str = "Este pedido já tem o documento.";
const TOO_LATE_TO_ATTACH: &str = "O prazo para anexar o documento terminou.";

fn refuse<T>(message: &str) -> Result<T, UseCaseError> {
    Err(UseCaseError::Refused(message.into()))
}

pub struct PostgresErasureRequestRepository {
    pool: PgPool,
}

impl PostgresErasureRequestRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct RequestRow {
    contact_id: Uuid,
    target: String,
    block: Option<String>,
    document_id: Option<Uuid>,
    broker_member_id: Uuid,
    requested_by_member_id: Uuid,
    status: String,
    contest_until: Date,
    attach_until: Option<Date>,
    is_attached: bool,
    requested_by_user_id: Uuid,
    is_told: bool,
}

fn target(
    kind: &str,
    block: Option<&str>,
    document_id: Option<Uuid>,
) -> Result<ErasureTarget, UseCaseError> {
    let target = match kind {
        "contact" => Some(ErasureTarget::Contact),
        "block" => block.and_then(DataBlock::parse).map(ErasureTarget::Block),
        _ => document_id.map(ErasureTarget::File),
    };
    stored("erasure_requests.target", target)
}

type ExportRow = (
    String,
    Option<String>,
    Option<Uuid>,
    String,
    Option<String>,
    Option<String>,
    OffsetDateTime,
);

pub async fn list_of(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
) -> Result<Vec<ExportedErasureRequest>, UseCaseError> {
    let rows: Vec<ExportRow> = sqlx::query_as(
        "SELECT target, block, document_id, status, reason, contest_reason, created_at \
         FROM customers.erasure_requests WHERE workspace_id = $1 AND contact_id = $2 \
         ORDER BY created_at, id",
    )
    .bind(workspace_id)
    .bind(contact_id)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(
            |(kind, block, document_id, status, reason, contest_reason, created_at)| {
                Ok(ExportedErasureRequest {
                    target: target(&kind, block.as_deref(), document_id)?,
                    status: stored("erasure_requests.status", ErasureStatus::parse(&status))?,
                    reason,
                    contest_reason,
                    created_at,
                })
            },
        )
        .collect()
}

impl RequestRow {
    fn target(&self) -> Result<ErasureTarget, UseCaseError> {
        target(&self.target, self.block.as_deref(), self.document_id)
    }

    fn terms(&self) -> ErasureTerms {
        ErasureTerms {
            contest_until: self.contest_until,
            attach_until: self.attach_until,
            is_attached: self.is_attached,
        }
    }
}

async fn lock_request(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    id: Uuid,
) -> Result<RequestRow, UseCaseError> {
    Ok(sqlx::query_as(
        "SELECT contact_id, target, block, document_id, broker_member_id, requested_by_member_id, \
         status, contest_until, attach_until, attachment_key IS NOT NULL AS is_attached, \
         requested_by_user_id, term_told_at IS NOT NULL AS is_told \
         FROM customers.erasure_requests WHERE workspace_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(workspace_id)
    .bind(id)
    .fetch_one(conn)
    .await?)
}

/// Only what the broker recorded needs a request: the rest is erased at once.
async fn is_of_broker(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    broker: Uuid,
    target: ErasureTarget,
) -> Result<bool, UseCaseError> {
    let (sql, block, document_id) = match target {
        ErasureTarget::Contact => return Ok(true),
        ErasureTarget::Block(block) => (
            "SELECT $5::uuid IS NULL AND EXISTS (SELECT FROM customers.contact_data_facts \
             WHERE workspace_id = $1 AND contact_id = $2 AND member_id = $3 AND block = $4)",
            Some(block.as_str()),
            None,
        ),
        ErasureTarget::File(id) => (
            "SELECT $4::text IS NULL AND EXISTS (SELECT FROM customers.contact_documents f \
             WHERE f.workspace_id = $1 AND f.id = $5 AND f.sender_member_id = $3 AND f.deleted_at IS NULL \
             AND (f.contact_id = $2 OR (f.contact_id IS NULL AND EXISTS ( \
                 SELECT FROM customers.deal_parties p WHERE p.workspace_id = f.workspace_id \
                 AND p.deal_id = f.deal_id AND p.contact_id = $2))))",
            None,
            Some(id),
        ),
    };
    Ok(sqlx::query_scalar(sql)
        .bind(workspace_id)
        .bind(contact_id)
        .bind(broker)
        .bind(block)
        .bind(document_id)
        .fetch_one(conn)
        .await?)
}

/// The caller tells the broker in the same transaction: the 5 days are already running.
async fn reserve_email(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    contact_id: Uuid,
    broker: Uuid,
    now: OffsetDateTime,
) -> Result<(), UseCaseError> {
    sqlx::query(
        "INSERT INTO customers.erasure_request_emails (id, workspace_id, contact_id, member_id, day, \
         next_attempt_at) VALUES ($1, $2, $3, $4, $5, $6) \
         ON CONFLICT (workspace_id, contact_id, day) DO NOTHING",
    )
    .bind(Uuid::now_v7())
    .bind(workspace_id)
    .bind(contact_id)
    .bind(broker)
    .bind(clock::business_date(now))
    .bind(now)
    .execute(conn)
    .await?;
    Ok(())
}

fn member_of(scope: Scope) -> Result<AgencyMember, UseCaseError> {
    scope.agency_member().ok_or(UseCaseError::Forbidden)
}

#[async_trait]
impl ErasureRequestRepository for PostgresErasureRequestRepository {
    async fn open(
        &self,
        scope: Scope,
        request: NewErasureRequest<'_>,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<OpenErasure, UseCaseError> {
        let who = member_of(scope)?;
        if !who.is_manager {
            return Err(UseCaseError::Forbidden);
        }
        let NewErasureRequest {
            author_id,
            contact_id,
            target,
            reason,
            attachment,
        } = request;
        let workspace_id = scope.workspace_id();
        let mut tx = self.pool.begin().await?;
        let owner: Option<Uuid> = sqlx::query_scalar(
            "SELECT owner_member_id FROM customers.contacts WHERE workspace_id = $1 AND id = $2 \
             AND deleted_at IS NULL AND transferred_at IS NULL FOR UPDATE",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(UseCaseError::NotFound("contact"))?;
        let Some(broker) = owner.filter(|owner| *owner != who.id) else {
            return refuse(NOT_NEEDED);
        };
        if !is_of_broker(&mut tx, workspace_id, contact_id, broker, target).await? {
            return refuse(NOT_NEEDED);
        }
        if target == ErasureTarget::Contact {
            let deal_ids = lock_deals(&mut tx, workspace_id, contact_id).await?;
            let closed_on = last_closing(&mut tx, workspace_id, contact_id, &deal_ids).await?;
            if let Some(closed_on) = closed_on
                && clock::business_date(now) < retention::may_erase_from(closed_on)
            {
                return Ok(OpenErasure::Retained { closed_on });
            }
        }
        let fell_before: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT FROM customers.erasure_requests \
             WHERE workspace_id = $1 AND contact_id = $2 AND status = 'fallen')",
        )
        .bind(workspace_id)
        .bind(contact_id)
        .fetch_one(&mut *tx)
        .await?;
        if fell_before && attachment.is_none() {
            return refuse(NEEDS_THE_DOCUMENT);
        }
        let id = Uuid::now_v7();
        let terms = ErasureTerms::starting(now, attachment.is_some());
        let (block, document_id) = match target {
            ErasureTarget::Contact => (None, None),
            ErasureTarget::Block(block) => (Some(block.as_str()), None),
            ErasureTarget::File(id) => (None, Some(id)),
        };
        let attached = attachment.as_ref();
        sqlx::query(
            "INSERT INTO customers.erasure_requests (id, workspace_id, contact_id, target, block, \
             document_id, broker_member_id, requested_by_member_id, reason, created_at, contest_until, \
             attachment_key, attachment_sha256, attached_at, attached_by_member_id, requested_by_user_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
        )
        .bind(id)
        .bind(workspace_id)
        .bind(contact_id)
        .bind(target.as_str())
        .bind(block)
        .bind(document_id)
        .bind(broker)
        .bind(who.id)
        .bind(reason)
        .bind(now)
        .bind(terms.contest_until)
        .bind(attached.map(|file| &file.storage_key))
        .bind(attached.map(|file| file.sha256.as_slice()))
        .bind(attached.map(|_| now))
        .bind(attached.map(|_| who.id))
        .bind(author_id)
        .execute(&mut *tx)
        .await
        .map_err(|error| match &error {
            sqlx::Error::Database(database)
                if database.constraint() == Some("erasure_requests_open_unique") =>
            {
                UseCaseError::Refused(ALREADY_OPEN.into())
            }
            _ => error.into(),
        })?;
        let kind = OwnerNoticeKind::ErasureRequested;
        tell_member(
            &mut tx,
            workspace_id,
            contact_id,
            broker,
            (kind, Some(who.id)),
            now,
        )
        .await?;
        reserve_email(&mut tx, workspace_id, contact_id, broker, now).await?;
        let change = ErasureChange {
            request_id: id,
            contact_id,
            target,
        };
        outbox::publish(&mut tx, &audit(change)?).await?;
        tx.commit().await?;
        Ok(OpenErasure::Opened(id))
    }

    async fn answer(
        &self,
        scope: Scope,
        id: Uuid,
        answer: ErasureAnswer,
        now: OffsetDateTime,
        audit: ErasureRequestAudit<'_>,
    ) -> Result<(), UseCaseError> {
        let who = member_of(scope)?;
        let workspace_id = scope.workspace_id();
        let not_found = || UseCaseError::NotFound("erasure_request");
        let mut tx = self.pool.begin().await?;
        // The contact first, as every other write does. It may be gone already.
        sqlx::query_scalar::<_, Uuid>(
            "SELECT c.id FROM customers.contacts c JOIN customers.erasure_requests r \
             ON r.workspace_id = c.workspace_id AND r.contact_id = c.id \
             WHERE r.workspace_id = $1 AND r.id = $2 FOR UPDATE OF c",
        )
        .bind(workspace_id)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(not_found)?;
        let row = lock_request(&mut tx, workspace_id, id).await?;
        let is_broker = who.id == row.broker_member_id;
        if !is_broker && !who.is_manager {
            return Err(not_found());
        }
        if is_broker != matches!(answer, ErasureAnswer::Contest { .. }) {
            return Err(UseCaseError::Forbidden);
        }
        let status = ErasureStatus::parse(&row.status);
        if stored("erasure_requests.status", status)? != ErasureStatus::Open {
            return refuse(NO_LONGER_OPEN);
        }
        let terms = row.terms();
        let (told, kind) = match &answer {
            ErasureAnswer::Contest { reason } => {
                if terms.is_contested() {
                    return refuse(ALREADY_CONTESTED);
                }
                if !terms.can_contest(now) {
                    return refuse(TOO_LATE_TO_CONTEST);
                }
                sqlx::query(
                    "UPDATE customers.erasure_requests SET contested_at = $3, contested_by_member_id = $4, \
                     contest_reason = $5, attach_until = $6 WHERE workspace_id = $1 AND id = $2",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(now)
                .bind(who.id)
                .bind(reason)
                .bind(terms.contested(now).attach_until)
                .execute(&mut *tx)
                .await?;
                (
                    row.requested_by_member_id,
                    OwnerNoticeKind::ErasureContested,
                )
            }
            ErasureAnswer::Attach(file) => {
                if terms.is_attached {
                    return refuse(ALREADY_ATTACHED);
                }
                if !terms.can_attach(now) {
                    return refuse(TOO_LATE_TO_ATTACH);
                }
                sqlx::query(
                    "UPDATE customers.erasure_requests SET attachment_key = $3, attachment_sha256 = $4, \
                     attached_at = $5, attached_by_member_id = $6 WHERE workspace_id = $1 AND id = $2",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(&file.storage_key)
                .bind(file.sha256.as_slice())
                .bind(now)
                .bind(who.id)
                .execute(&mut *tx)
                .await?;
                (row.broker_member_id, OwnerNoticeKind::ErasureAttached)
            }
            ErasureAnswer::Cancel => {
                sqlx::query(
                    "UPDATE customers.erasure_requests SET status = 'cancelled', closed_at = $3, \
                     cancelled_by_member_id = $4 WHERE workspace_id = $1 AND id = $2",
                )
                .bind(workspace_id)
                .bind(id)
                .bind(now)
                .bind(who.id)
                .execute(&mut *tx)
                .await?;
                (row.broker_member_id, OwnerNoticeKind::ErasureCancelled)
            }
        };
        let change = ErasureChange {
            request_id: id,
            contact_id: row.contact_id,
            target: row.target()?,
        };
        let about = (kind, Some(who.id));
        tell_member(&mut tx, workspace_id, row.contact_id, told, about, now).await?;
        outbox::publish(&mut tx, &audit(change)?).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn list_due(&self, now: OffsetDateTime) -> Result<Vec<Uuid>, UseCaseError> {
        Ok(sqlx::query_scalar(
            "SELECT id FROM customers.erasure_requests WHERE status = 'open' AND ( \
             (contest_until < $1 AND (retained_until IS NULL OR retained_until <= $1)) \
             OR (attach_until IS NOT NULL AND attached_at IS NULL AND term_told_at IS NULL)) \
             ORDER BY contest_until, id",
        )
        .bind(clock::business_date(now))
        .fetch_all(&self.pool)
        .await?)
    }

    async fn settle(
        &self,
        id: Uuid,
        now: OffsetDateTime,
        audit: SettledAudit<'_>,
    ) -> Result<Option<SettledErasure>, UseCaseError> {
        let mut tx = self.pool.begin().await?;
        // Also a customer already removed: the person asked, and the data is still there.
        let (workspace_id, contact_id, is_anonymized): (Uuid, Uuid, bool) = sqlx::query_as(
            "SELECT c.workspace_id, c.id, c.anonymized_at IS NOT NULL FROM customers.contacts c \
             JOIN customers.erasure_requests r ON r.workspace_id = c.workspace_id \
             AND r.contact_id = c.id WHERE r.id = $1 FOR UPDATE OF c",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let row = lock_request(&mut tx, workspace_id, id).await?;
        if row.status != ErasureStatus::Open.as_str() {
            return Ok(None);
        }
        let (terms, target) = (row.terms(), row.target()?);
        let status = match terms.step(now) {
            ErasureStep::Wait => {
                if terms.is_ending(now) && !row.is_told {
                    sqlx::query(
                        "UPDATE customers.erasure_requests SET term_told_at = $3 \
                         WHERE workspace_id = $1 AND id = $2",
                    )
                    .bind(workspace_id)
                    .bind(id)
                    .bind(now)
                    .execute(&mut *tx)
                    .await?;
                    let about = (OwnerNoticeKind::ErasureTermEnding, None);
                    let asked_by = row.requested_by_member_id;
                    tell_member(&mut tx, workspace_id, contact_id, asked_by, about, now).await?;
                    tx.commit().await?;
                }
                return Ok(None);
            }
            ErasureStep::Fall => ErasureStatus::Fallen,
            ErasureStep::Apply => ErasureStatus::Applied,
        };
        let erased = match target {
            _ if status == ErasureStatus::Fallen || is_anonymized => Erased::default(),
            ErasureTarget::Contact => {
                let deal_ids = lock_deals(&mut tx, workspace_id, contact_id).await?;
                let closed_on = last_closing(&mut tx, workspace_id, contact_id, &deal_ids).await?;
                if let Some(from) = closed_on.map(retention::may_erase_from)
                    && clock::business_date(now) < from
                {
                    sqlx::query(
                        "UPDATE customers.erasure_requests SET retained_until = $3 \
                         WHERE workspace_id = $1 AND id = $2",
                    )
                    .bind(workspace_id)
                    .bind(id)
                    .bind(from)
                    .execute(&mut *tx)
                    .await?;
                    tx.commit().await?;
                    return Ok(None);
                }
                erase(&mut tx, workspace_id, contact_id, &deal_ids, now).await?
            }
            ErasureTarget::Block(block) => {
                erase_block(&mut tx, workspace_id, contact_id, block, now).await?;
                Erased::default()
            }
            ErasureTarget::File(document_id) => {
                erase_file(&mut tx, workspace_id, document_id, now).await?
            }
        };
        sqlx::query(
            "UPDATE customers.erasure_requests SET status = $3, closed_at = $4 \
             WHERE workspace_id = $1 AND id = $2",
        )
        .bind(workspace_id)
        .bind(id)
        .bind(status.as_str())
        .bind(now)
        .execute(&mut *tx)
        .await?;
        let kind = match status {
            ErasureStatus::Applied => OwnerNoticeKind::ErasureApplied,
            _ => OwnerNoticeKind::ErasureFallen,
        };
        for member_id in [row.broker_member_id, row.requested_by_member_id] {
            let about = (kind, None);
            tell_member(&mut tx, workspace_id, contact_id, member_id, about, now).await?;
        }
        let settled = SettledErasure {
            workspace_id,
            asked_by: row.requested_by_user_id,
            change: ErasureChange {
                request_id: id,
                contact_id,
                target,
            },
            status,
            erased,
        };
        let mut event = audit(&settled)?;
        if target == ErasureTarget::Contact && status == ErasureStatus::Applied {
            let scope = Scope::everything_in(workspace_id);
            event = cancel_open(&mut tx, scope, contact_id, Cancelled::Any, event).await?;
        }
        outbox::publish(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(Some(settled))
    }
}
